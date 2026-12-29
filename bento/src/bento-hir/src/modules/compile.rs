//! Resolve std.compile before specialization. Successful checks emit no code.
use super::*;

enum Constant {
    Bool(bool),
    Int(i64),
}

pub(super) fn require(expr: &Expr, span: Span, message: &str) -> Result<()> {
    match evaluate(expr, span, true)? {
        Constant::Bool(true) => Ok(()),
        Constant::Bool(false) => Err((span, message.to_owned())),
        Constant::Int(_) => Err((span, "expected a compile-time boolean".into())),
    }
}

fn evaluate(expr: &Expr, span: Span, active: bool) -> Result<Constant> {
    use Constant::*;
    use Op::*;
    let invalid = || (span, "expected a constant boolean or int expression".into());
    let arithmetic = || {
        (
            span,
            "compile-time integer overflow or division by zero".into(),
        )
    };
    Ok(match expr {
        Expr::Boolean(b) => Bool(*b),
        Expr::Number(n) => Int(i64::try_from(*n).map_err(|_| arithmetic())?),
        Expr::Unary(Not, a) => {
            let Bool(x) = evaluate(a, span, active)? else {
                return Err(invalid());
            };
            Bool(!x)
        }
        Expr::Unary(Neg, a) => {
            if matches!(**a, Expr::Number(n) if n == 1 << 63) {
                return Ok(Int(i64::MIN));
            }
            let Int(x) = evaluate(a, span, active)? else {
                return Err(invalid());
            };
            Int(if active {
                x.checked_neg().ok_or_else(arithmetic)?
            } else {
                0
            })
        }
        Expr::Binary(op, a, b) => {
            let left = evaluate(a, span, active)?;
            // Type-check both sides, but skip arithmetic traps on a short-circuited path.
            let skip = matches!((op, &left), (And, Bool(false)) | (Or, Bool(true)));
            let right = evaluate(b, span, active && !skip)?;
            match (left, op, right) {
                (Bool(a), And, Bool(b)) => Bool(a && b),
                (Bool(a), Or, Bool(b)) => Bool(a || b),
                (Bool(a), Eq, Bool(b)) => Bool(a == b),
                (Bool(a), Ne, Bool(b)) => Bool(a != b),
                (Int(a), Eq, Int(b)) => Bool(a == b),
                (Int(a), Ne, Int(b)) => Bool(a != b),
                (Int(a), Lt, Int(b)) => Bool(a < b),
                (Int(a), Le, Int(b)) => Bool(a <= b),
                (Int(a), Gt, Int(b)) => Bool(a > b),
                (Int(a), Ge, Int(b)) => Bool(a >= b),
                (Int(_), Add | Sub | Mul | Div | Rem, Int(_)) if !active => Int(0),
                (Int(a), op, Int(b)) => Int(match op {
                    Add => a.checked_add(b),
                    Sub => a.checked_sub(b),
                    Mul => a.checked_mul(b),
                    Div => a.checked_div(b),
                    Rem => a.checked_rem(b),
                    _ => return Err(invalid()),
                }
                .ok_or_else(arithmetic)?),
                _ => return Err(invalid()),
            }
        }
        _ => return Err(invalid()),
    })
}
