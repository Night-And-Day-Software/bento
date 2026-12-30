//! Implement verified prelude methods using Keldro's normal calling convention.
use super::*;
use cranelift_codegen::ir::{Block, Value};
use mir::HeapOp::{self, *};

fn write_row(b: &mut FunctionBuilder, row: Value, values: &[Value]) {
    for (i, &value) in values.iter().enumerate() {
        b.ins().store(MemFlags::new(), value, row, (16 * i) as i32);
    }
}

pub fn emit(
    m: &mut ObjectModule,
    b: &mut FunctionBuilder,
    entry: Block,
    f: &mir::Body,
    op: HeapOp,
    item: &[Ty],
) -> Result<()> {
    let params = b.block_params(entry).to_vec();
    let args = &params[..f.params];
    let mut result = vec![];
    let word = types::I64;
    let flags = MemFlags::new();
    if let New(_) = op {
        let width = b.ins().iconst(word, item.len() as i64);
        let handle = helper(m, b, "keldro_heap_new", &[width], Some(word))?.unwrap();
        for (i, t) in item.iter().enumerate() {
            let index = b.ins().iconst(word, i as i64);
            let tag = b.ins().iconst(
                word,
                match t {
                    Ty::String => 1,
                    Ty::Heap => 2,
                    _ => 0,
                },
            );
            helper(m, b, "keldro_heap_tag", &[handle, index, tag], None)?;
        }
        for values in args.chunks_exact(item.len()) {
            let row = helper(m, b, "keldro_heap_push", &[handle], Some(word))?.unwrap();
            write_row(b, row, values);
        }
        result.push(handle);
    } else {
        let handle = if matches!(op, IntoInner) {
            args[0]
        } else {
            b.ins().load(word, flags, args[0], 0)
        };
        match op {
            Len => result.push(helper(m, b, "keldro_heap_len", &[handle], Some(word))?.unwrap()),
            Clear => {
                helper(m, b, "keldro_heap_clear", &[handle], None)?;
            }
            Push => {
                let row = helper(m, b, "keldro_heap_push", &[handle], Some(word))?.unwrap();
                write_row(b, row, &args[1..]);
            }
            Get(..) | Set(_) | Pop | IntoInner => {
                let row = if matches!(op, Pop | IntoInner) {
                    helper(m, b, "keldro_heap_pop", &[handle], Some(word))?.unwrap()
                } else {
                    let index = if matches!(op, Get(true, _) | Set(true)) {
                        args[1]
                    } else {
                        b.ins().iconst(word, 0)
                    };
                    helper(m, b, "keldro_heap_at", &[handle, index], Some(word))?.unwrap()
                };
                if let Set(indexed) = op {
                    helper(m, b, "keldro_heap_release", &[handle, row], None)?;
                    write_row(b, row, &args[1 + usize::from(indexed)..]);
                } else {
                    for (i, &t) in item.iter().enumerate() {
                        let offset = (16 * i) as i32;
                        if matches!(op, Get(_, Mode::Shared | Mode::Exclusive)) {
                            result.push(b.ins().iadd_imm(row, i64::from(offset)));
                        } else {
                            let mut value = b.ins().load(native(t), flags, row, offset);
                            if matches!(op, Get(..)) && t.is_owner() {
                                let name = if t == Ty::Heap {
                                    "keldro_heap_clone"
                                } else {
                                    "keldro_clone"
                                };
                                value = helper(m, b, name, &[value], Some(word))?.unwrap();
                            }
                            result.push(value);
                        }
                    }
                    if matches!(op, IntoInner) {
                        helper(m, b, "keldro_heap_drop", &[handle], None)?;
                    }
                }
            }
            New(_) => unreachable!(),
        }
    }
    if !f.record.is_empty() {
        write_row(b, params[f.params], &result);
        result.clear();
    }
    b.ins().return_(&result);
    Ok(())
}
