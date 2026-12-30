use super::*;
use cranelift_codegen::ir::Value;

pub fn render(
    m: &mut ObjectModule,
    b: &mut FunctionBuilder,
    ty: Ty,
    spec: crate::ast::Format,
    value: Value,
) -> Result<Option<Value>> {
    let width = i64::from(spec.width);
    let width = b
        .ins()
        .iconst(types::I64, if spec.zero { -width } else { width });
    let (name, args) = match ty {
        Ty::Boolean => ("keldro_format_bool", vec![value, width]),
        Ty::Char => ("keldro_format_char", vec![value, width]),
        Ty::String => ("keldro_format_string", vec![value, width]),
        Ty::F32 | Ty::F64 => {
            let v = if ty == Ty::F32 {
                b.ins().fpromote(types::F64, value)
            } else {
                value
            };
            let style = match spec.style {
                0 if spec.precision.is_some() => b'f',
                other => other,
            };
            let precision = spec.precision.unwrap_or(if style != 0 {
                6
            } else if ty == Ty::F32 {
                7
            } else {
                15
            });
            let style = b.ins().iconst(types::I64, i64::from(style));
            let precision = b.ins().iconst(types::I64, i64::from(precision));
            ("keldro_format_float", vec![v, style, precision, width])
        }
        _ => {
            let v = if ty.bits() == 128 {
                value
            } else if ty.signed() {
                b.ins().sextend(types::I128, value)
            } else {
                b.ins().uextend(types::I128, value)
            };
            let signed = b.ins().iconst(types::I64, i64::from(ty.signed()));
            let style = b.ins().iconst(types::I64, i64::from(spec.style));
            ("keldro_format_int", vec![v, signed, style, width])
        }
    };
    helper(m, b, name, &args, Some(types::I64))
}
