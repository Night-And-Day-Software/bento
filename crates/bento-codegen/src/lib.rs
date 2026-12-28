use anyhow::{Result, anyhow};
use bento_ast::{Comparison, Mode, Ty};
use bento_mir::{self as mir, Inst};
use cranelift_codegen::{
    ir::{
        AbiParam, InstBuilder, MemFlags, StackSlotData, StackSlotKind, TrapCode, condcodes::IntCC,
        types,
    },
    settings::{self, Configurable},
};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{DataDescription, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

pub fn object(program: &mir::Program) -> Result<Vec<u8>> {
    let functions = program.bodies();
    let mut flags = settings::builder();
    flags.set("is_pic", "true")?;
    let isa = cranelift_native::builder()
        .map_err(|e| anyhow!(e))?
        .finish(settings::Flags::new(flags))?;
    let mut module = ObjectModule::new(ObjectBuilder::new(isa, "bento", default_libcall_names())?);
    let int = AbiParam::new(types::I64);
    let mut print_sig = module.make_signature();
    print_sig.params.push(int);
    let print = module.declare_function("bento_println", Linkage::Import, &print_sig)?;
    let print_bool = module.declare_function("bento_print_boolean", Linkage::Import, &print_sig)?;
    let print_string =
        module.declare_function("bento_print_string", Linkage::Import, &print_sig)?;
    let drop_string = module.declare_function("bento_drop", Linkage::Import, &print_sig)?;
    let mut clone_sig = print_sig.clone();
    clone_sig.returns.push(int);
    let clone_string = module.declare_function("bento_clone", Linkage::Import, &clone_sig)?;
    // Declare all signatures first so forward calls work.
    let mut declarations = vec![];
    for (i, f) in functions.iter().enumerate() {
        let mut sig = module.make_signature();
        sig.params.resize(f.params, int);
        // Aggregate results use a caller-owned stack buffer passed last.
        if !f.record.is_empty() {
            sig.params.push(int);
        }
        let id = if f.main {
            sig.returns.push(AbiParam::new(types::I32));
            module.declare_function("main", Linkage::Export, &sig)?
        } else {
            if f.result_ty.is_some() {
                sig.returns.push(int);
            }
            module.declare_function(&format!("bento_fn_{i}"), Linkage::Local, &sig)?
        };
        declarations.push((id, sig));
    }
    for (f, (id, sig)) in functions.iter().zip(&declarations) {
        let mut ctx = module.make_context();
        ctx.func.signature = sig.clone();
        let mut builder_ctx = FunctionBuilderContext::new();
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut builder_ctx);
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        b.seal_block(entry);
        // All supported hosts use 64-bit pointers. Borrowed parameters already
        // hold the caller's slot address, so reborrows preserve identity.
        let zero = b.ins().iconst(types::I64, 0);
        let blocks: Vec<_> = f.labels.iter().map(|_| b.create_block()).collect();
        let mut slots = Vec::new();
        for (i, slot) in f.slots.iter().enumerate() {
            let address = if slot.mode == Mode::Owned || i >= f.params {
                let stack = b.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    8,
                    3,
                ));
                let addr = b.ins().stack_addr(types::I64, stack, 0);
                if i < f.params {
                    let arg = b.block_params(entry)[i];
                    b.ins().store(MemFlags::new(), arg, addr, 0);
                } else if slot.ty == Ty::String {
                    b.ins().store(MemFlags::new(), zero, addr, 0);
                }
                addr
            } else if i < f.params {
                b.block_params(entry)[i]
            } else {
                zero
            };
            slots.push(address);
        }
        let mut initialized = vec![None; slots.len()];
        for inst in &f.code {
            if let Inst::Destroy(d) = inst
                && f.slots[d.start].mode == Mode::Owned
                && initialized[d.start].is_none()
            {
                let flag = b.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    8,
                    3,
                ));
                let value = b.ins().iconst(types::I64, i64::from(d.start < f.params));
                b.ins().stack_store(value, flag, 0);
                initialized[d.start] = Some(flag);
            }
        }
        let one = b.ins().iconst(types::I64, 1);
        let mut regs: Vec<Option<cranelift_codegen::ir::Value>> = vec![];
        for inst in &f.code {
            let get = |i: usize| regs[i].expect("MIR used a void instruction as a value");
            let target = match *inst {
                Inst::Load(i)
                | Inst::Take(i)
                | Inst::Transfer(i)
                | Inst::Address(i, _)
                | Inst::Release(i)
                | Inst::Store(i, _)
                | Inst::End(i) => {
                    if i >= f.params
                        && f.slots[i].mode != Mode::Owned
                        && !matches!(inst, Inst::End(_))
                    {
                        b.ins().load(types::I64, MemFlags::new(), slots[i], 0)
                    } else {
                        slots[i]
                    }
                }
                _ => zero,
            };
            // Nested classes can share their first leaf. Its flag stays live
            // through all enclosing and nested destructors until the leaf ends.
            if let Inst::End(i) | Inst::Take(i) = *inst
                && let Some(flag) = initialized[i]
            {
                b.ins().stack_store(zero, flag, 0);
            }
            let value = match *inst {
                Inst::Require(_) => None,
                Inst::Destroy(d) if f.slots[d.start].mode == Mode::Exclusive => {
                    // Replacing a borrowed instance runs its destructor on the
                    // caller's storage. The caller retains its initialization flag.
                    let mut args = Vec::with_capacity(d.len);
                    for (i, &slot) in slots.iter().enumerate().skip(d.start).take(d.len) {
                        args.push(if i < f.params {
                            slot
                        } else {
                            b.ins().load(types::I64, MemFlags::new(), slot, 0)
                        });
                    }
                    let callee = module.declare_func_in_func(declarations[d.function].0, b.func);
                    b.ins().call(callee, &args);
                    None
                }
                Inst::Destroy(d) => {
                    let flag = initialized[d.start].unwrap();
                    let live = b.ins().stack_load(types::I64, flag, 0);
                    let run = b.create_block();
                    let after = b.create_block();
                    b.ins().brif(live, run, &[], after, &[]);
                    b.switch_to_block(run);
                    let callee = module.declare_func_in_func(declarations[d.function].0, b.func);
                    b.ins().call(callee, &slots[d.start..d.start + d.len]);
                    b.ins().jump(after, &[]);
                    b.switch_to_block(after);
                    None
                }
                Inst::Label(l) => {
                    b.switch_to_block(blocks[l]);
                    None
                }
                Inst::Branch(r, t, e) => {
                    b.ins().brif(get(r), blocks[t], &[], blocks[e], &[]);
                    None
                }
                Inst::Jump(l) => {
                    b.ins().jump(blocks[l], &[]);
                    None
                }
                Inst::ReturnRecord(ref fields) => {
                    let dst = b.block_params(entry)[f.params];
                    for (i, &r) in fields.iter().enumerate() {
                        b.ins().store(MemFlags::new(), get(r), dst, (i * 8) as i32);
                    }
                    b.ins().return_(&[]);
                    None
                }
                Inst::Field(base, index) => {
                    Some(
                        b.ins()
                            .load(types::I64, MemFlags::new(), get(base), (index * 8) as i32),
                    )
                }
                Inst::ReadRef(r) => {
                    let ptr = get(r);
                    Some(b.ins().load(types::I64, MemFlags::new(), ptr, 0))
                }
                Inst::Exit(r) => {
                    let result = if f.main {
                        Some(b.ins().iconst(types::I32, 0))
                    } else {
                        r.map(get)
                    };
                    b.ins().return_(result.as_slice());
                    None
                }
                Inst::Compare(op, a, c) => {
                    let cc = match op {
                        Comparison::Eq => IntCC::Equal,
                        Comparison::Ne => IntCC::NotEqual,
                        Comparison::Lt => IntCC::SignedLessThan,
                        Comparison::Le => IntCC::SignedLessThanOrEqual,
                        Comparison::Gt => IntCC::SignedGreaterThan,
                        Comparison::Ge => IntCC::SignedGreaterThanOrEqual,
                    };
                    let flag = b.ins().icmp(cc, get(a), get(c));
                    Some(b.ins().uextend(types::I64, flag))
                }
                Inst::Pin(i, r) => {
                    b.ins().store(MemFlags::new(), get(r), slots[i], 0);
                    None
                }
                Inst::Discard(_) => None,
                Inst::Load(i) | Inst::Take(i) => {
                    let value = b.ins().load(types::I64, MemFlags::new(), target, 0);
                    if matches!(inst, Inst::Take(_)) && f.slots[i].ty == Ty::String {
                        b.ins().store(MemFlags::new(), zero, target, 0);
                    }
                    Some(value)
                }
                Inst::End(i) if f.slots[i].mode != Mode::Owned || f.slots[i].ty != Ty::String => {
                    None
                }
                Inst::Release(_) | Inst::End(_) => {
                    // A moved or never initialized string has a null drop flag.
                    let ptr = b.ins().load(types::I64, MemFlags::new(), target, 0);
                    let drop_block = b.create_block();
                    let after = b.create_block();
                    b.ins().brif(ptr, drop_block, &[], after, &[]);
                    b.switch_to_block(drop_block);
                    let release = module.declare_func_in_func(drop_string, b.func);
                    b.ins().call(release, &[ptr]);
                    b.ins().store(MemFlags::new(), zero, target, 0);
                    b.ins().jump(after, &[]);
                    b.switch_to_block(after);
                    None
                }
                Inst::Address(..) | Inst::Transfer(_) => Some(target),
                Inst::Store(i, r) => {
                    if let Some(flag) = initialized[i] {
                        b.ins().stack_store(one, flag, 0);
                    }
                    b.ins().store(MemFlags::new(), get(r), target, 0);
                    None
                }
                Inst::String(ref text) => {
                    let mut data = DataDescription::new();
                    let mut bytes = text.as_bytes().to_vec();
                    bytes.push(0);
                    data.define(bytes.into_boxed_slice());
                    let data_id = module.declare_anonymous_data(false, false)?;
                    module.define_data(data_id, &data)?;
                    let global = module.declare_data_in_func(data_id, b.func);
                    let ptr = b.ins().global_value(types::I64, global);
                    let clone = module.declare_func_in_func(clone_string, b.func);
                    let call = b.ins().call(clone, &[ptr]);
                    Some(b.inst_results(call)[0])
                }
                Inst::Clone(r) | Inst::Drop(r) | Inst::Print(_, r) => {
                    let id = match inst {
                        Inst::Clone(_) => clone_string,
                        Inst::Drop(_) => drop_string,
                        Inst::Print(Ty::Boolean, _) => print_bool,
                        Inst::Print(Ty::String, _) => print_string,
                        _ => print,
                    };
                    let callee = module.declare_func_in_func(id, b.func);
                    let call = b.ins().call(callee, &[get(r)]);
                    b.inst_results(call).first().copied()
                }
                Inst::Boolean(v) => Some(b.ins().iconst(types::I64, i64::from(v))),
                Inst::Int(n) => Some(b.ins().iconst(types::I64, n)),
                Inst::CheckedAdd(a, c) => {
                    let (sum, overflow) = b.ins().sadd_overflow(get(a), get(c));
                    b.ins().trapnz(overflow, TrapCode::INTEGER_OVERFLOW);
                    Some(sum)
                }
                Inst::Call(i, ref args) => {
                    let callee = module.declare_func_in_func(declarations[i].0, b.func);
                    let mut args: Vec<_> = args.iter().copied().map(get).collect();
                    if functions[i].record.is_empty() {
                        let call = b.ins().call(callee, &args);
                        b.inst_results(call).first().copied()
                    } else {
                        let size = u32::try_from(functions[i].record.len() * 8)?;
                        let buffer = b.create_sized_stack_slot(StackSlotData::new(
                            StackSlotKind::ExplicitSlot,
                            size,
                            3,
                        ));
                        let addr = b.ins().stack_addr(types::I64, buffer, 0);
                        args.push(addr);
                        b.ins().call(callee, &args);
                        Some(addr)
                    }
                }
            };
            regs.push(value);
        }
        if !matches!(
            f.code.last(),
            Some(Inst::Exit(_) | Inst::ReturnRecord(_) | Inst::Jump(_) | Inst::Branch(..))
        ) {
            let result = if f.main {
                Some(b.ins().iconst(types::I32, 0))
            } else {
                f.result.and_then(|r| regs[r])
            };
            b.ins().return_(result.as_slice());
        }
        b.seal_all_blocks();
        b.finalize();
        ctx.verify(module.isa())
            .map_err(|e| anyhow!("Cranelift verification failed: {e}"))?;
        module.define_function(*id, &mut ctx)?;
    }
    Ok(module.finish().emit()?)
}

#[cfg(test)]
mod tests {
    use std::{fs, process::Command};
    use {bento_hir as hir, bento_mir as mir, bento_parser as syntax};

    fn trace(source: &str) -> std::process::Output {
        trace_program(source, false)
    }
    fn trace_program(source: &str, reads: bool) -> std::process::Output {
        let ast = syntax::parse(source).unwrap();
        let program = mir::check(hir::resolve(&ast).unwrap()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("program.o"), super::object(&program).unwrap()).unwrap();
        fs::write(root.join("io.c"), include_str!("../../../runtime/io.c")).unwrap();
        fs::write(
            root.join("trace.c"),
            include_str!("../tests/fixtures/trace.c"),
        )
        .unwrap();
        let status = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
            .current_dir(root)
            .args(reads.then_some("-DTRACE_READS"))
            .args(["program.o", "trace.c", "-o", "program"])
            .status()
            .unwrap();
        assert!(status.success());
        let result = Command::new(root.join("program")).output().unwrap();
        assert!(result.status.success(), "{result:?}");
        result
    }

    #[test]
    fn mixed_record_cleanup() {
        let result = trace_program(include_str!("../../../examples/ownership_records.b"), true);
        assert_eq!(
            String::from_utf8(result.stderr).unwrap(),
            "+0 key
+1 other
+2 owned
=1 other
+3 changed
-1 other
=0 key
=2 owned
+4 owned
-4 owned
-2 owned
-3 changed
-0 key
"
        );
    }

    #[test]
    fn class_drops_precede_field_release() {
        let result = trace_program(include_str!("../tests/fixtures/classes.b"), true);
        assert_eq!(
            result.stdout,
            b"second\ngroup\nnested\nlocal\nresult\nloop\nloop\nfirst\nthird\n"
        );
        assert_eq!(
            String::from_utf8(result.stderr).unwrap(),
            "+0 first
+1 second
+2 third
=1 second
-1 second
+3 nested
+4 group
=4 group
-4 group
=3 nested
-3 nested
+5 local
+6 result
=5 local
-5 local
=6 result
-6 result
+7 loop
=7 loop
-7 loop
+8 loop
=8 loop
-8 loop
=0 first
-0 first
=2 third
-2 third
"
        );
    }

    #[test]
    fn native_control_flow_drops() {
        let result = trace(include_str!("../tests/fixtures/cleanup.b"));
        assert_eq!(result.stdout, b"out\n");
        assert_eq!(
            String::from_utf8(result.stderr).unwrap(),
            "+0 outer
+1 item
-1 item
+2 item
-2 item
+3 item
+4 out
-3 item
-0 outer
-4 out
+5 leave
-5 leave
+6 exit
-6 exit
"
        );
    }

    #[test]
    fn native_destruction_trace() {
        let result = trace(include_str!("../tests/fixtures/destruction.b"));
        assert_eq!(result.stdout, b"temporary\nfirst\nnew\nsecond\n");
        assert_eq!(
            String::from_utf8(result.stderr).unwrap(),
            "+0 first
+1 second
+2 first
+3 inner
-3 inner
+4 new
-0 first
+5 discarded
+6 inner
-6 inner
-5 discarded
+7 temporary
+8 inner
-8 inner
-7 temporary
-1 second
-2 first
-4 new
"
        );
    }
}
