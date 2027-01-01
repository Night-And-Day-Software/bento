//! Narrow integers use sign- or zero-extended words at slot and call boundaries.
use crate::ast::{Mode, Op, Ty};
use anyhow::Result;
use cranelift_codegen::ir::{
    AbiParam, InstBuilder, TrapCode, Type, Value,
    condcodes::{FloatCC, IntCC},
    types::*,
};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{Linkage, Module};
use cranelift_object::ObjectModule;

pub fn native(t: Ty) -> Type {
    match t {
        Ty::F32 => F32,
        Ty::F64 => F64,
        Ty::I128 | Ty::U128 => I128,
        _ => I64,
    }
}
pub fn abi(t: Ty, mode: Mode) -> Type {
    if mode == Mode::Owned { native(t) } else { I64 }
}
pub fn helper(
    m: &mut ObjectModule,
    b: &mut FunctionBuilder,
    name: &str,
    args: &[Value],
    result: Option<Type>,
) -> Result<Option<Value>> {
    let mut sig = m.make_signature();
    sig.params.extend(
        args.iter()
            .map(|&a| AbiParam::new(b.func.dfg.value_type(a))),
    );
    sig.returns.extend(result.map(AbiParam::new));
    let id = m.declare_function(name, Linkage::Import, &sig)?;
    let f = m.declare_func_in_func(id, b.func);
    let call = b.ins().call(f, args);
    Ok(b.inst_results(call).first().copied())
}

pub fn literal(b: &mut FunctionBuilder, t: Ty, n: u128) -> Value {
    match native(t) {
        F32 => b.ins().f32const(f32::from_bits(n as u32)),
        F64 => b.ins().f64const(f64::from_bits(n as u64)),
        I128 => {
            let lo = b.ins().iconst(I64, n as i64);
            let hi = b.ins().iconst(I64, (n >> 64) as i64);
            b.ins().iconcat(lo, hi)
        }
        _ => b.ins().iconst(I64, n as i64),
    }
}

const OVERFLOW: TrapCode = TrapCode::INTEGER_OVERFLOW;
fn narrow(b: &mut FunctionBuilder, t: Ty, v: Value, checked: bool) -> Value {
    let ty = match t.bits() {
        8 => I8,
        16 => I16,
        32 => I32,
        _ => return v,
    };
    let small = b.ins().ireduce(ty, v);
    let result = if t.signed() {
        b.ins().sextend(I64, small)
    } else {
        b.ins().uextend(I64, small)
    };
    if checked {
        let changed = b.ins().icmp(IntCC::NotEqual, v, result);
        b.ins().trapnz(changed, OVERFLOW);
    }
    result
}

pub fn unary(b: &mut FunctionBuilder, op: Op, t: Ty, v: Value) -> Value {
    match op {
        Op::Not => b.ins().bxor_imm(v, 1),
        Op::Invert => {
            let inv = b.ins().bnot(v);
            narrow(b, t, inv, false)
        }
        Op::Neg if t.float() => b.ins().fneg(v),
        Op::Neg => {
            let zero = literal(b, t, 0);
            let (v, overflow) = b.ins().ssub_overflow(zero, v);
            b.ins().trapnz(overflow, OVERFLOW);
            narrow(b, t, v, true)
        }
        _ => unreachable!(),
    }
}

pub fn binary(
    m: &mut ObjectModule,
    b: &mut FunctionBuilder,
    op: Op,
    t: Ty,
    a: Value,
    c: Value,
) -> Result<Value> {
    use Op::*;
    if op.comparison() {
        let flag = if t.float() {
            let cc = match op {
                Eq => FloatCC::Equal,
                Ne => FloatCC::NotEqual,
                Lt => FloatCC::LessThan,
                Le => FloatCC::LessThanOrEqual,
                Gt => FloatCC::GreaterThan,
                Ge => FloatCC::GreaterThanOrEqual,
                _ => unreachable!(),
            };
            b.ins().fcmp(cc, a, c)
        } else {
            let cc = match op {
                Eq => IntCC::Equal,
                Ne => IntCC::NotEqual,
                Lt => IntCC::SignedLessThan,
                Le => IntCC::SignedLessThanOrEqual,
                Gt => IntCC::SignedGreaterThan,
                Ge => IntCC::SignedGreaterThanOrEqual,
                _ => unreachable!(),
            };
            b.ins()
                .icmp(if t.signed() { cc } else { cc.unsigned() }, a, c)
        };
        return Ok(b.ins().uextend(I64, flag));
    }
    if t.float() {
        return Ok(match op {
            Add => b.ins().fadd(a, c),
            Sub => b.ins().fsub(a, c),
            Mul => b.ins().fmul(a, c),
            Div => b.ins().fdiv(a, c),
            Rem => helper(
                m,
                b,
                if t == Ty::F32 { "fmodf" } else { "fmod" },
                &[a, c],
                Some(native(t)),
            )?
            .unwrap(),
            _ => unreachable!(),
        });
    }
    if t.bits() == 128 && matches!(op, Mul | Div | Rem) {
        let name = format!("parcel_{}_{op:?}", t.name()).to_lowercase();
        return Ok(helper(m, b, &name, &[a, c], Some(I128))?.unwrap());
    }
    let value = match op {
        WrapAdd | WrapSub | WrapMul => {
            let v = match op {
                WrapAdd => b.ins().iadd(a, c),
                WrapSub => b.ins().isub(a, c),
                _ => b.ins().imul(a, c),
            };
            return Ok(narrow(b, t, v, false));
        }
        BitAnd => b.ins().band(a, c),
        BitOr => b.ins().bor(a, c),
        Xor => b.ins().bxor(a, c),
        Shl | Shr => {
            let width = literal(b, t, t.bits() as u128);
            let invalid = b.ins().icmp(IntCC::UnsignedGreaterThanOrEqual, c, width);
            b.ins().trapnz(invalid, OVERFLOW);
            let count = b.ins().ireduce(I32, c);
            let v = match op {
                Shl => b.ins().ishl(a, count),
                _ if t.signed() => b.ins().sshr(a, count),
                _ => b.ins().ushr(a, count),
            };
            return Ok(narrow(b, t, v, false));
        }
        Div if t.signed() => b.ins().sdiv(a, c),
        Div => b.ins().udiv(a, c),
        Rem if t.signed() => {
            let min = b
                .ins()
                .icmp_imm(IntCC::Equal, a, -(1i128 << (t.bits() - 1)) as i64);
            let neg = b.ins().icmp_imm(IntCC::Equal, c, -1);
            let invalid = b.ins().band(min, neg);
            b.ins().trapnz(invalid, OVERFLOW);
            b.ins().srem(a, c)
        }
        Rem => b.ins().urem(a, c),
        _ => {
            let (v, overflow) = match (op, t.signed()) {
                (Add, true) => b.ins().sadd_overflow(a, c),
                (Add, false) => b.ins().uadd_overflow(a, c),
                (Sub, true) => b.ins().ssub_overflow(a, c),
                (Sub, false) => b.ins().usub_overflow(a, c),
                (Mul, true) => b.ins().smul_overflow(a, c),
                (Mul, false) => b.ins().umul_overflow(a, c),
                _ => unreachable!(),
            };
            b.ins().trapnz(overflow, OVERFLOW);
            v
        }
    };
    Ok(narrow(b, t, value, true))
}

pub fn cast(
    m: &mut ObjectModule,
    b: &mut FunctionBuilder,
    from: Ty,
    to: Ty,
    v: Value,
) -> Result<Value> {
    if from == to || from.pointer() || to.pointer() {
        return Ok(v);
    }
    if from.float() && to.float() {
        if to == Ty::F64 {
            return Ok(b.ins().fpromote(F64, v));
        }
        let v32 = b.ins().fdemote(F32, v);
        let abs = b.ins().fabs(v);
        let max = b.ins().f64const(f32::MAX as f64);
        let overflow = b.ins().fcmp(FloatCC::GreaterThan, abs, max);
        b.ins().trapnz(overflow, OVERFLOW);
        return Ok(v32);
    }
    if (from.float() || to.float()) && (from.bits() == 128 || to.bits() == 128) {
        let name = format!("parcel_{}_to_{}", from.name(), to.name());
        return Ok(helper(m, b, &name, &[v], Some(native(to)))?.unwrap());
    }
    if to.float() {
        return Ok(if from.signed() {
            b.ins().fcvt_from_sint(native(to), v)
        } else {
            b.ins().fcvt_from_uint(native(to), v)
        });
    }
    let v = if from.float() {
        if to.signed() {
            b.ins().fcvt_to_sint(I64, v)
        } else {
            b.ins().fcvt_to_uint(I64, v)
        }
    } else {
        let zero = literal(b, from, 0);
        if from.signed() && !to.signed()
            || !from.signed() && to.signed() && from.bits() >= 64 && from.bits() >= to.bits()
        {
            let negative = b.ins().icmp(IntCC::SignedLessThan, v, zero);
            b.ins().trapnz(negative, OVERFLOW);
        }
        if from.bits() == 128 && to.bits() == 128 {
            return Ok(v);
        }
        if from.bits() == 128 {
            let max = literal(
                b,
                from,
                if to.signed() {
                    i64::MAX as u128
                } else {
                    u64::MAX as u128
                },
            );
            let high = b.ins().icmp(
                if from.signed() {
                    IntCC::SignedGreaterThan
                } else {
                    IntCC::UnsignedGreaterThan
                },
                v,
                max,
            );
            b.ins().trapnz(high, OVERFLOW);
            if from.signed() && to.signed() {
                let min = literal(b, from, i64::MIN as u128);
                let low = b.ins().icmp(IntCC::SignedLessThan, v, min);
                b.ins().trapnz(low, OVERFLOW);
            }
            b.ins().ireduce(I64, v)
        } else if to.bits() == 128 {
            if from.signed() {
                b.ins().sextend(I128, v)
            } else {
                b.ins().uextend(I128, v)
            }
        } else {
            v
        }
    };
    let v = narrow(b, to, v, true);
    if to == Ty::Char {
        let high = b.ins().icmp_imm(IntCC::UnsignedGreaterThan, v, 0x10ffff);
        let offset = b.ins().iadd_imm(v, -0xd800);
        let surrogate = b.ins().icmp_imm(IntCC::UnsignedLessThan, offset, 0x800);
        let invalid = b.ins().bor(high, surrogate);
        b.ins().trapnz(invalid, OVERFLOW);
    }
    Ok(v)
}
