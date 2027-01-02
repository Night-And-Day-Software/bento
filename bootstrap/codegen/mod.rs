mod bridge;
pub mod cache;
mod debug;
mod format;
mod heap;
mod numeric;
mod output;
use crate::ast::{Mode, Ty};
use crate::mir::{self as mir, Inst};
use anyhow::{Result, anyhow};
use cranelift_codegen::{
    ir::{AbiParam, InstBuilder, MemFlags, StackSlotData, StackSlotKind, types},
    settings::{self, Configurable},
};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{DataDescription, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};
use numeric::{abi, helper, native};

// Trace executables supply an allocation observer. Production builds have no
// dependency on the test harness.
#[cfg(test)]
macro_rules! runtime_events {
    () => {
        r#"declare extern "C" runtime_event(event: int, text: cstr)"#
    };
}
#[cfg(not(test))]
macro_rules! runtime_events {
    () => {
        "declare runtime_event(event: int, text: cstr) {}"
    };
}

pub fn object(program: &mir::Program) -> Result<Vec<u8>> {
    object_with_options(program, false)
}
pub fn object_with_options(program: &mir::Program, optimize: bool) -> Result<Vec<u8>> {
    build_object(program, optimize, None, None)
}
pub fn build_object(
    program: &mir::Program,
    optimize: bool,
    sources: Option<&crate::driver::Sources>,
    cache: Option<&mut cache::Cache>,
) -> Result<Vec<u8>> {
    bridge::combine(
        emit_object(program, native_isa(optimize)?, sources, cache)?,
        program.bodies(),
    )
}

pub fn cranelift_ir(program: &mir::Program, optimize: bool) -> Result<String> {
    let mut module = ObjectModule::new(ObjectBuilder::new(
        native_isa(optimize)?,
        "parcel",
        default_libcall_names(),
    )?);
    let mut text = String::new();
    emit(&mut module, program, false, Some(&mut text), None, None)?;
    Ok(text)
}

pub fn target_fingerprint(optimize: bool) -> Result<String> {
    let isa = native_isa(optimize)?;
    let flags = isa
        .isa_flags()
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!("{} {flags}", isa.triple()))
}
fn native_isa(optimize: bool) -> Result<cranelift_codegen::isa::OwnedTargetIsa> {
    let mut flags = settings::builder();
    if optimize {
        flags.set("opt_level", "speed")?;
    }
    flags.set("is_pic", "true")?;
    flags.set("enable_llvm_abi_extensions", "true")?;
    let isa = cranelift_native::builder()
        .map_err(|e| anyhow!(e))?
        .finish(settings::Flags::new(flags))?;
    Ok(isa)
}

fn emit_object(
    program: &mir::Program,
    isa: cranelift_codegen::isa::OwnedTargetIsa,
    sources: Option<&crate::driver::Sources>,
    mut cache: Option<&mut cache::Cache>,
) -> Result<Vec<u8>> {
    let mut module = ObjectModule::new(ObjectBuilder::new(isa, "parcel", default_libcall_names())?);
    let mut lines = vec![];
    emit(
        &mut module,
        program,
        false,
        None,
        sources.map(|_| &mut lines),
        cache.as_deref_mut(),
    )?;
    // The runtime has its own function indices and cannot see user declarations.
    let runtime = crate::parser::parse(concat!(
        // Only the embedded runtime can name this compiler-provided operation.
        "declare extern \"C\" runtime_write(fd: i32, text: cstr, size: usize) -> isize\n",
        include_str!("../../std/io.parcel"),
        include_str!("../../std/memory.parcel"),
        include_str!("../../std/storage.parcel"),
        include_str!("../../std/format.parcel"),
        include_str!("../../std/wide.parcel"),
        include_str!("../../std/decimal.parcel"),
        runtime_events!()
    ))
    .and_then(|p| crate::hir::resolve_module(&p, false))
    .and_then(mir::check)
    .map_err(|(span, msg)| anyhow!("embedded runtime at {span:?}: {msg}"))?;
    emit(&mut module, &runtime, true, None, None, cache)?;
    let mut product = module.finish();
    if let Some(s) = sources {
        for f in &mut lines {
            f.name = s.diagnostic(std::mem::take(&mut f.name));
        }
        debug::write(&mut product, s.paths().next().unwrap(), lines, |span| {
            let (file, local) = s.locate(span);
            (&file.path, &file.text, local.start)
        })?;
    }
    Ok(product.emit()?)
}

fn emit(
    module: &mut ObjectModule,
    program: &mir::Program,
    runtime: bool,
    mut dump: Option<&mut String>,
    mut lines: Option<&mut Vec<debug::Function<crate::ast::Span>>>,
    mut cache: Option<&mut cache::Cache>,
) -> Result<()> {
    let functions = program.bodies();
    let int = AbiParam::new(types::I64);
    let mut print_sig = module.make_signature();
    print_sig.params.push(int);
    let print = module.declare_function("parcel_println", Linkage::Import, &print_sig)?;
    let print_bool =
        module.declare_function("parcel_print_boolean", Linkage::Import, &print_sig)?;
    let print_string =
        module.declare_function("parcel_print_string", Linkage::Import, &print_sig)?;
    let drop_string = module.declare_function("parcel_drop", Linkage::Import, &print_sig)?;
    let drop_heap = module.declare_function("parcel_heap_drop", Linkage::Import, &print_sig)?;
    let mut clone_sig = print_sig.clone();
    clone_sig.returns.push(int);
    let clone_string = module.declare_function("parcel_clone", Linkage::Import, &clone_sig)?;
    let clone_heap = module.declare_function("parcel_heap_clone", Linkage::Import, &clone_sig)?;
    // Declare all signatures first so forward calls work.
    let mut declarations = vec![];
    for (i, f) in functions.iter().enumerate() {
        let mut sig = module.make_signature();
        let param = |t, mode| {
            if f.foreign.as_ref().is_some_and(|c| !c.needs_bridge()) {
                c_param(t)
            } else {
                AbiParam::new(abi(t, mode))
            }
        };
        sig.params
            .extend(f.slots[..f.params].iter().map(|s| param(s.ty, s.mode)));
        // Aggregate results use a caller-owned stack buffer passed last.
        if !f.record.is_empty() {
            sig.params.push(int);
        }
        let id = if f.main {
            sig.returns.push(AbiParam::new(types::I32));
            module.declare_function("main", Linkage::Export, &sig)?
        } else {
            if let Some(t) = f.result_ty {
                sig.returns.push(param(t, f.modes[0]));
            }
            if let Some(import) = &f.foreign {
                let symbol = if import.needs_bridge() {
                    format!("parcel_bridge_{i}")
                } else {
                    import.symbol.clone()
                };
                if runtime && symbol == "runtime_write" {
                    output::writer(module, &sig)?
                } else {
                    module.declare_function(&symbol, Linkage::Import, &sig)?
                }
            } else if runtime {
                module.declare_function(&format!("parcel_{}", f.name), Linkage::Local, &sig)?
            } else {
                module.declare_function(&format!("parcel_fn_{i}"), Linkage::Local, &sig)?
            }
        };
        declarations.push((id, sig));
    }
    let mut callbacks = std::collections::HashMap::new();
    for inst in functions.iter().flat_map(|f| &f.code) {
        if let Inst::Callback(i) = *inst
            && !callbacks.contains_key(&i)
        {
            callbacks.insert(i, callback(module, &functions[i], declarations[i].0, i)?);
        }
    }
    for (f, (id, sig)) in functions.iter().zip(&declarations) {
        if f.foreign.is_some() {
            continue;
        }
        let mut ctx = module.make_context();
        ctx.func.signature = sig.clone();
        let mut builder_ctx = FunctionBuilderContext::new();
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut builder_ctx);
        if lines.is_some() {
            b.set_srcloc(cranelift_codegen::ir::SourceLoc::new(0));
        }
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        b.seal_block(entry);
        // All supported hosts use 64-bit pointers. Borrowed parameters already
        // hold the caller's slot address, so reborrows preserve identity.
        let zero = b.ins().iconst(types::I64, 0);
        let blocks: Vec<_> = f.labels.iter().map(|_| b.create_block()).collect();
        let mut debug_slots = Vec::new();
        let mut slots = Vec::new();
        for (i, slot) in f.slots.iter().enumerate() {
            let address = if slot.mode == Mode::Owned || i >= f.params {
                let stack = b.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    abi(slot.ty, slot.mode).bytes(),
                    3,
                ));
                if lines.is_some() && slot.mode == Mode::Owned {
                    debug_slots.push((stack, slot));
                }
                let addr = b.ins().stack_addr(types::I64, stack, 0);
                if i < f.params {
                    let arg = b.block_params(entry)[i];
                    b.ins().store(MemFlags::new(), arg, addr, 0);
                } else if slot.ty.is_owner() {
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
        let mut guards = Vec::new();
        for (i, inst) in f.code.iter().enumerate() {
            if lines.is_some() {
                b.set_srcloc(cranelift_codegen::ir::SourceLoc::new(i as u32 + 1));
            }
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
                Inst::Heap(op, ref item) => {
                    heap::emit(module, &mut b, entry, f, op, item)?;
                    None
                }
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
                        b.ins().store(MemFlags::new(), get(r), dst, (i * 16) as i32);
                    }
                    b.ins().return_(&[]);
                    None
                }
                Inst::Field(base, index) => {
                    let Inst::Call(id, _) = f.code[base] else {
                        unreachable!()
                    };
                    let callee = &functions[id];
                    let ty = abi(callee.record[index], callee.modes[index]);
                    Some(
                        b.ins()
                            .load(ty, MemFlags::new(), get(base), (index * 16) as i32),
                    )
                }
                Inst::ReadRef(r, t) => {
                    let ptr = get(r);
                    Some(b.ins().load(native(t), MemFlags::new(), ptr, 0))
                }
                Inst::Panic(r) => {
                    helper(module, &mut b, "parcel_fail", &[get(r)], None)?;
                    None
                }
                Inst::Unreachable => {
                    b.ins()
                        .trap(cranelift_codegen::ir::TrapCode::unwrap_user(1));
                    None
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
                Inst::Guard(r, on_true) => {
                    let rhs = b.create_block();
                    let join = b.create_block();
                    b.append_block_param(join, types::I64);
                    let v = get(r);
                    if on_true {
                        b.ins().brif(v, join, &[v.into()], rhs, &[]);
                    } else {
                        b.ins().brif(v, rhs, &[], join, &[v.into()]);
                    }
                    guards.push(join);
                    b.switch_to_block(rhs);
                    None
                }
                Inst::Join(r) => {
                    let join = guards.pop().unwrap();
                    b.ins().jump(join, &[get(r).into()]);
                    b.switch_to_block(join);
                    Some(b.block_params(join)[0])
                }
                Inst::Unary(op, t, r) => Some(numeric::unary(&mut b, op, t, get(r))),
                Inst::Binary(op, t, a, c) => {
                    Some(numeric::binary(module, &mut b, op, t, get(a), get(c))?)
                }
                Inst::Callback(i) => {
                    let target = module.declare_func_in_func(callbacks[&i], b.func);
                    Some(b.ins().func_addr(types::I64, target))
                }
                Inst::RawLoad(Ty::Ptr(p), a) => {
                    let ty = p.element;
                    let mem = cranelift_codegen::ir::Type::int(ty.bits() as u16).unwrap();
                    let v = b.ins().load(
                        if ty.float() { native(ty) } else { mem },
                        MemFlags::new(),
                        get(a),
                        0,
                    );
                    Some(if ty.integer() && ty.bits() < 64 {
                        if ty.signed() {
                            b.ins().sextend(types::I64, v)
                        } else {
                            b.ins().uextend(types::I64, v)
                        }
                    } else {
                        v
                    })
                }
                Inst::RawStore(Ty::Ptr(p), a, r) => {
                    let mut v = get(r);
                    if p.element.integer() && p.element.bits() < 64 {
                        v = b.ins().ireduce(
                            cranelift_codegen::ir::Type::int(p.element.bits() as u16).unwrap(),
                            v,
                        );
                    }
                    b.ins().store(MemFlags::new(), v, get(a), 0);
                    None
                }
                Inst::Offset(Ty::Ptr(p), a, r) => {
                    let delta = b.ins().imul_imm(get(r), i64::from(p.element.bits() / 8));
                    Some(b.ins().iadd(get(a), delta))
                }
                Inst::RawStore(..) | Inst::RawLoad(..) | Inst::Offset(..) => unreachable!(),
                Inst::Cast(from, to, r) => Some(numeric::cast(module, &mut b, from, to, get(r))?),
                Inst::Pin(i, r) => {
                    b.ins().store(MemFlags::new(), get(r), slots[i], 0);
                    None
                }
                Inst::Discard(_) => None,
                Inst::Load(i) | Inst::Take(i) => {
                    let value = b
                        .ins()
                        .load(native(f.slots[i].ty), MemFlags::new(), target, 0);
                    if matches!(inst, Inst::Take(_)) && f.slots[i].ty.is_owner() {
                        b.ins().store(MemFlags::new(), zero, target, 0);
                    }
                    Some(value)
                }
                Inst::End(i) if f.slots[i].mode != Mode::Owned || !f.slots[i].ty.is_owner() => None,
                Inst::Release(i) | Inst::End(i) => {
                    // A moved or never initialized owner has a null drop flag.
                    let ptr = b.ins().load(types::I64, MemFlags::new(), target, 0);
                    let drop_block = b.create_block();
                    let after = b.create_block();
                    b.ins().brif(ptr, drop_block, &[], after, &[]);
                    b.switch_to_block(drop_block);
                    let release = module.declare_func_in_func(
                        if f.slots[i].ty == Ty::Heap {
                            drop_heap
                        } else {
                            drop_string
                        },
                        b.func,
                    );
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
                Inst::Format(t, spec, r) => format::render(module, &mut b, t, spec, get(r))?,
                Inst::JoinStrings(ref parts) => {
                    let stack = b.create_sized_stack_slot(StackSlotData::new(
                        StackSlotKind::ExplicitSlot,
                        u32::try_from(parts.len() * 8)?,
                        3,
                    ));
                    for (i, &r) in parts.iter().enumerate() {
                        b.ins().stack_store(get(r), stack, (i * 8) as i32);
                    }
                    let addr = b.ins().stack_addr(types::I64, stack, 0);
                    let count = b.ins().iconst(types::I64, parts.len() as i64);
                    helper(
                        module,
                        &mut b,
                        "parcel_join",
                        &[addr, count],
                        Some(types::I64),
                    )?
                }
                Inst::StringData(a) => Some(b.ins().load(types::I64, MemFlags::new(), get(a), 0)),
                Inst::TakeUtf8(a) => {
                    // Consume the adapter buffer after creating a traced string.
                    let copy = helper(module, &mut b, "parcel_clone", &[get(a)], Some(types::I64))?;
                    helper(module, &mut b, "bt_heap_free", &[get(a)], None)?;
                    copy
                }
                Inst::KeyHash(t, a) => {
                    let word = types::I64;
                    let addr = get(a);
                    let raw = b.ins().load(
                        if t == Ty::F32 { types::I32 } else { word },
                        MemFlags::new(),
                        addr,
                        0,
                    );
                    let bits = match t {
                        Ty::String => {
                            helper(module, &mut b, "parcel_hash_text", &[raw], Some(word))?.unwrap()
                        }
                        Ty::I128 | Ty::U128 => {
                            let hi = b.ins().load(word, MemFlags::new(), addr, 8);
                            let rotated = b.ins().rotl_imm(hi, 29);
                            b.ins().bxor(raw, rotated)
                        }
                        // Drop the sign bit so both representations of zero agree.
                        Ty::F32 => {
                            let magnitude = b.ins().band_imm(raw, 0x7fffffff);
                            b.ins().uextend(word, magnitude)
                        }
                        Ty::F64 => b.ins().band_imm(raw, i64::MAX),
                        _ => raw,
                    };
                    // SplitMix64 finalizer. The resulting index is nonnegative.
                    let mut h = bits;
                    for (shift, factor) in [(30, 0xbf58476d1ce4e5b9u64), (27, 0x94d049bb133111eb)] {
                        let high = b.ins().ushr_imm(h, shift);
                        let folded = b.ins().bxor(h, high);
                        h = b.ins().imul_imm(folded, factor as i64);
                    }
                    let high = b.ins().ushr_imm(h, 31);
                    let mixed = b.ins().bxor(h, high);
                    Some(b.ins().band_imm(mixed, i64::MAX))
                }
                Inst::StringBytes(a) => {
                    let a = b.ins().load(types::I64, MemFlags::new(), get(a), 0);
                    helper(module, &mut b, "strlen", &[a], Some(types::I64))?
                }
                Inst::StringConcat(a, c) => {
                    let args = [a, c].map(|r| b.ins().load(types::I64, MemFlags::new(), get(r), 0));
                    helper(module, &mut b, "parcel_concat", &args, Some(types::I64))?
                }
                Inst::StringEqual(args) => {
                    let args = args.map(|(r, borrowed)| {
                        if borrowed {
                            b.ins().load(types::I64, MemFlags::new(), get(r), 0)
                        } else {
                            get(r)
                        }
                    });
                    let cmp = helper(module, &mut b, "strcmp", &args, Some(types::I32))?.unwrap();
                    let equal =
                        b.ins()
                            .icmp_imm(cranelift_codegen::ir::condcodes::IntCC::Equal, cmp, 0);
                    Some(b.ins().uextend(types::I64, equal))
                }
                Inst::CString(ref text) | Inst::String(ref text) => {
                    let mut data = DataDescription::new();
                    let mut bytes = text.as_bytes().to_vec();
                    bytes.push(0);
                    data.define(bytes.into_boxed_slice());
                    let data_id = module.declare_anonymous_data(false, false)?;
                    module.define_data(data_id, &data)?;
                    let global = module.declare_data_in_func(data_id, b.func);
                    let ptr = b.ins().global_value(types::I64, global);
                    if matches!(inst, Inst::CString(_)) {
                        Some(ptr)
                    } else {
                        let clone = module.declare_func_in_func(clone_string, b.func);
                        let call = b.ins().call(clone, &[ptr]);
                        Some(b.inst_results(call)[0])
                    }
                }
                Inst::Print(t, r)
                    if t.numeric() && !t.signed() || t.bits() == 128 || t == Ty::Char =>
                {
                    let symbol = match t {
                        Ty::Char => "parcel_print_char",
                        Ty::F32 => "parcel_print_f32",
                        Ty::F64 => "parcel_print_f64",
                        Ty::I128 => "parcel_print_i128",
                        Ty::U128 => "parcel_print_u128",
                        _ => "parcel_print_unsigned",
                    };
                    helper(module, &mut b, symbol, &[get(r)], None)?;
                    None
                }
                Inst::Clone(_, r) | Inst::Drop(r) | Inst::Print(_, r) => {
                    let id = match inst {
                        Inst::Clone(Ty::Heap, _) => clone_heap,
                        Inst::Clone(..) => clone_string,
                        Inst::Drop(_) => drop_string,
                        Inst::Print(Ty::Boolean, _) => print_bool,
                        Inst::Print(Ty::String, _) => print_string,
                        _ => print,
                    };
                    let callee = module.declare_func_in_func(id, b.func);
                    let call = b.ins().call(callee, &[get(r)]);
                    b.inst_results(call).first().copied()
                }
                Inst::InactiveOwner(_) => Some(zero),
                Inst::Boolean(v) => Some(b.ins().iconst(types::I64, i64::from(v))),
                Inst::Literal(t, n) => Some(numeric::literal(&mut b, t, n)),
                Inst::Call(i, ref args) => {
                    let callee = module.declare_func_in_func(declarations[i].0, b.func);
                    let mut args: Vec<_> = args.iter().copied().map(get).collect();
                    if functions[i]
                        .foreign
                        .as_ref()
                        .is_some_and(|c| !c.needs_bridge())
                    {
                        for (arg, param) in args.iter_mut().zip(&declarations[i].1.params) {
                            if param.value_type.is_int() && param.value_type.bits() < 64 {
                                *arg = b.ins().ireduce(param.value_type, *arg);
                            }
                        }
                        let call = b.ins().call(callee, &args);
                        b.inst_results(call).first().copied().map(|v| {
                            match functions[i].result_ty {
                                Some(Ty::I8 | Ty::I16 | Ty::I32) => b.ins().sextend(types::I64, v),
                                Some(Ty::U8 | Ty::U16 | Ty::U32) => b.ins().uextend(types::I64, v),
                                _ => v,
                            }
                        })
                    } else if functions[i].record.is_empty() {
                        let call = b.ins().call(callee, &args);
                        b.inst_results(call).first().copied()
                    } else {
                        let size = u32::try_from(functions[i].record.len() * 16)?;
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
            Some(
                Inst::Heap(..)
                    | Inst::Unreachable
                    | Inst::Exit(_)
                    | Inst::ReturnRecord(_)
                    | Inst::Jump(_)
                    | Inst::Branch(..)
            )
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
        if let Some(text) = dump.as_deref_mut() {
            use std::fmt::Write;
            writeln!(text, "; {}\n{}", f.name, ctx.func.display())?;
        } else {
            if let Some(cache) = cache.as_deref_mut() {
                let (_, hit) = ctx
                    .compile_with_cache(module.isa(), cache, &mut Default::default())
                    .map_err(|e| anyhow!("{e:?}"))?;
                if hit {
                    cache.reused += 1;
                } else {
                    cache.compiled += 1;
                }
                let buf = &ctx.compiled_code().unwrap().buffer;
                let relocs = buf
                    .relocs()
                    .iter()
                    .map(|r| cranelift_module::ModuleReloc::from_mach_reloc(r, &ctx.func, *id))
                    .collect::<Vec<_>>();
                module.define_function_bytes(*id, buf.alignment as u64, buf.data(), &relocs)?;
            } else {
                module.define_function(*id, &mut ctx)?;
            }
            if let Some(lines) = lines.as_deref_mut() {
                let buf = &ctx.compiled_code().unwrap().buffer;
                let rows = buf
                    .get_srclocs_sorted()
                    .iter()
                    .filter_map(|r| {
                        let index = r.loc.bits();
                        if index == u32::MAX {
                            return None;
                        }
                        Some((
                            r.start,
                            if index == 0 {
                                f.span
                            } else {
                                f.spans[index as usize - 1]
                            },
                        ))
                    })
                    .collect();
                let locals = debug_slots
                    .into_iter()
                    .map(|(stack, slot)| debug::Local {
                        name: slot.name.clone(),
                        ty: slot.ty.name().into(),
                        offset: ctx.compiled_code().unwrap().sized_stackslot_offsets[stack],
                    })
                    .collect();
                lines.push(debug::Function {
                    locals,
                    id: *id,
                    name: f.name.clone(),
                    size: buf.data().len() as u64,
                    rows,
                });
            }
        }
    }
    let tests: Vec<_> = functions
        .iter()
        .zip(&declarations)
        .filter_map(|(f, (id, _))| f.test.as_ref().map(|_| *id))
        .collect();
    if !tests.is_empty() {
        test_entry(module, &tests)?;
    }
    Ok(())
}

// The CLI launches this private binary once per test with its numeric index.
// Keep the harness outside Parcel so it can coexist with a user-defined main.
fn test_entry(module: &mut ObjectModule, tests: &[cranelift_module::FuncId]) -> Result<()> {
    use cranelift_codegen::ir::condcodes::IntCC;
    use cranelift_frontend::Switch;

    let ptr = module.target_config().pointer_type();
    let mut parse = module.make_signature();
    parse.params.push(AbiParam::new(ptr));
    parse.returns.push(AbiParam::new(types::I32));
    let atoi = module.declare_function("atoi", Linkage::Import, &parse)?;
    let mut ctx = module.make_context();
    let sig = &mut ctx.func.signature;
    sig.params
        .extend([AbiParam::new(types::I32), AbiParam::new(ptr)]);
    sig.returns.push(AbiParam::new(types::I32));
    let main = module.declare_function("main", Linkage::Export, sig)?;
    let mut builder = FunctionBuilderContext::new();
    let mut b = FunctionBuilder::new(&mut ctx.func, &mut builder);
    let entry = b.create_block();
    let dispatch = b.create_block();
    let invalid = b.create_block();
    b.append_block_params_for_function_params(entry);
    b.switch_to_block(entry);
    let argc = b.block_params(entry)[0];
    let argv = b.block_params(entry)[1];
    let valid = b.ins().icmp_imm(IntCC::Equal, argc, 2);
    b.ins().brif(valid, dispatch, &[], invalid, &[]);
    b.switch_to_block(dispatch);
    let arg = b.ins().load(ptr, MemFlags::new(), argv, ptr.bytes() as i32);
    let atoi = module.declare_func_in_func(atoi, b.func);
    let call = b.ins().call(atoi, &[arg]);
    let index = b.inst_results(call)[0];
    let mut switch = Switch::new();
    let mut blocks = vec![];
    for i in 0..tests.len() {
        let block = b.create_block();
        switch.set_entry(i as u128, block);
        blocks.push(block);
    }
    switch.emit(&mut b, index, invalid);
    for (block, &test) in blocks.into_iter().zip(tests) {
        b.switch_to_block(block);
        let f = module.declare_func_in_func(test, b.func);
        b.ins().call(f, &[]);
        let ok = b.ins().iconst(types::I32, 0);
        b.ins().return_(&[ok]);
    }
    b.switch_to_block(invalid);
    let error = b.ins().iconst(types::I32, 2);
    b.ins().return_(&[error]);
    b.seal_all_blocks();
    b.finalize();
    ctx.verify(module.isa())
        .map_err(|e| anyhow!("test entry verification failed: {e}"))?;
    module.define_function(main, &mut ctx)?;
    Ok(())
}

fn c_param(t: Ty) -> AbiParam {
    if t.integer() && t.bits() < 64 {
        let param = AbiParam::new(cranelift_codegen::ir::Type::int(t.bits() as u16).unwrap());
        if t.signed() {
            param.sext()
        } else {
            param.uext()
        }
    } else {
        AbiParam::new(native(t))
    }
}

// A C caller passes narrow integers at their declared width. Parcel uses
// extended values internally, so only the wrapper address may escape.
fn callback(
    module: &mut ObjectModule,
    f: &mir::Body,
    target: cranelift_module::FuncId,
    index: usize,
) -> Result<cranelift_module::FuncId> {
    let mut ctx = module.make_context();
    let sig = &mut ctx.func.signature;
    let params = &f.slots[..f.params];
    sig.params.extend(params.iter().map(|p| c_param(p.ty)));
    sig.returns.extend(f.result_ty.map(c_param));
    let id = module.declare_function(&format!("parcel_callback_{index}"), Linkage::Local, sig)?;
    let mut builder = FunctionBuilderContext::new();
    let mut b = FunctionBuilder::new(&mut ctx.func, &mut builder);
    let entry = b.create_block();
    b.append_block_params_for_function_params(entry);
    b.switch_to_block(entry);
    let mut args = b.block_params(entry).to_vec();
    for (arg, p) in args.iter_mut().zip(params) {
        if p.ty.integer() && p.ty.bits() < 64 {
            *arg = if p.ty.signed() {
                b.ins().sextend(types::I64, *arg)
            } else {
                b.ins().uextend(types::I64, *arg)
            };
        }
    }
    let callee = module.declare_func_in_func(target, b.func);
    let call = b.ins().call(callee, &args);
    let result = f.result_ty.map(|t| {
        let v = b.inst_results(call)[0];
        if t.integer() && t.bits() < 64 {
            b.ins().ireduce(c_param(t).value_type, v)
        } else {
            v
        }
    });
    b.ins().return_(result.as_slice());
    b.seal_all_blocks();
    b.finalize();
    module.define_function(id, &mut ctx)?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use std::{fs, process::Command};
    use {crate::hir, crate::mir, crate::parser as syntax};

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn native_object_formats() {
        use crate::driver::{Mode, Sources, check_file};
        use cranelift_codegen::settings::{self, Configurable};
        let path = std::path::Path::new("examples/collections_tests.parcel");
        let program = check_file(
            path,
            fs::read_to_string(path).unwrap(),
            &mut Sources::default(),
            Mode::Test,
        )
        .unwrap();
        for (target, magic) in [
            ("x86_64-pc-windows-gnu", &[0x64, 0x86][..]),
            ("x86_64-apple-darwin", &[0xcf, 0xfa, 0xed, 0xfe][..]),
            ("x86_64-unknown-linux-gnu", b"\x7fELF"),
        ] {
            let mut flags = settings::builder();
            flags.set("is_pic", "true").unwrap();
            flags.set("enable_llvm_abi_extensions", "true").unwrap();
            let isa = cranelift_codegen::isa::lookup(target.parse().unwrap())
                .unwrap()
                .finish(settings::Flags::new(flags))
                .unwrap();
            let bytes = super::emit_object(&program, isa, None, None).unwrap();
            assert!(bytes.starts_with(magic), "{target}");
            use object::{Object, ObjectSymbol};
            let file = object::File::parse(bytes.as_slice()).unwrap();
            let imports = file
                .symbols()
                .filter(|s| s.is_undefined())
                .any(|s| matches!(s.name(), Ok("write" | "_write")));
            assert_eq!(imports, !target.contains("linux"), "{target}");
        }
    }

    fn trace(source: &str) -> std::process::Output {
        trace_program(source, false)
    }
    fn trace_program(source: &str, reads: bool) -> std::process::Output {
        let ast = syntax::parse(source).unwrap();
        let program = mir::check(hir::resolve(&ast).unwrap()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("program.o"), super::object(&program).unwrap()).unwrap();
        let status = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
            .current_dir(root)
            .args(["--edition=2024", "-Cpanic=abort"])
            .args(reads.then_some("--cfg=trace_reads"))
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/trace.rs"
            ))
            .args(["-Clink-arg=program.o", "-o", "program"])
            .status()
            .unwrap();
        assert!(status.success());
        let result = Command::new(root.join("program")).output().unwrap();
        assert!(result.status.success(), "{result:?}");
        result
    }

    #[test]
    fn enum_cleanup_only_releases_active_payloads() {
        let result = trace_program(
            r#"@bake(std.io)
declare enum Message { Empty; First(s:string); Second(t:string) }
declare main(){
    var m=Message.First("one")
    const copy=m.clone()
    m=Second("two")
    match copy {case First(s){io.println(s)}; case _ {}}
    m=Empty
    const empty=m.clone()
}"#,
            true,
        );
        assert_eq!(result.stdout, b"one\n");
        assert_eq!(
            result.stderr,
            b"+0 one\n+1 one\n+2 two\n-0 one\n=1 one\n-1 one\n-2 two\n"
        );
    }

    #[test]
    fn indexed_replacement_and_partial_moves() {
        let result = trace_program(
            r#"@bake(std.io)
declare main() {
    var items = [("one", 1), ("two", 2)]
    const i = 1
    items[i].0 = "new"
    io.println(items[i].0)
    const first = move items[0].0
    io.println(first)
}"#,
            true,
        );
        assert_eq!(result.stdout, b"new\none\n");
        assert_eq!(
            result.stderr,
            b"+0 one\n+1 two\n+2 new\n-1 two\n=2 new\n=0 one\n-0 one\n-2 new\n"
        );
    }

    #[test]
    fn mixed_record_cleanup() {
        let result = trace_program(
            include_str!("../../examples/ownership_records.parcel"),
            true,
        );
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
        let result = trace_program(include_str!("../../tests/fixtures/classes.parcel"), true);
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
        let result = trace(include_str!("../../tests/fixtures/cleanup.parcel"));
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
        let result = trace(include_str!("../../tests/fixtures/destruction.parcel"));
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
