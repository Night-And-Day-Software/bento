//! Validate static proofs at declaration and discharge parameter-dependent
//! conditions at each typed call. Successful checks emit no code.
use super::*;

enum Constant {
    Bool(bool),
    Int(i64),
}

fn no_locals(name: &Name) -> Result<Constant> {
    Err((
        name.1,
        "expected a constant boolean or int expression".into(),
    ))
}

// Inactive evaluation checks both operands without executing arithmetic on
// placeholder values. This catches invalid proofs even in unused functions.
pub(super) fn depends_on_parameters(
    expr: &Expr,
    span: Span,
    params: &[(Name, Annotation)],
) -> Result<bool> {
    let mut dependent = false;
    let ty = evaluate(expr, span, false, &mut |name| {
        dependent = true;
        let Some((_, t)) = params.iter().find(|(p, _)| p.0 == name.0) else {
            return Err((
                name.1,
                format!("'{}' is not a static proof parameter", name.0),
            ));
        };
        match (t.mode, Ty::parse(&t.name.0)) {
            (Mode::Owned, Some(Ty::Int)) => Ok(Constant::Int(0)),
            (Mode::Owned, Some(Ty::Boolean)) => Ok(Constant::Bool(false)),
            _ => Err((
                name.1,
                "static proof requires an owned int or boolean parameter".into(),
            )),
        }
    })?;
    if !matches!(ty, Constant::Bool(_)) {
        return Err((span, "expected a compile-time boolean".into()));
    }
    Ok(dependent)
}

pub(crate) fn check_call(f: &syntax::Function, args: &[&Expr], site: Span) -> Result<()> {
    for condition in &f.static_conditions {
        let value = evaluate(condition, site, true, &mut |name| {
            let Some((_, arg)) = f.params.iter().zip(args).find(|((p, _), _)| p.0 == name.0) else {
                return Err((site, format!("missing static argument '{}'", name.0)));
            };
            evaluate(arg, site, true, &mut no_locals).map_err(|(_, reason)| {
                (
                    site,
                    format!(
                        "compile.prevent: cannot prove '{}' at this call: {reason}",
                        name.0
                    ),
                )
            })
        })?;
        if !matches!(value, Constant::Bool(true)) {
            return Err((
                site,
                format!("compile.prevent: proof failed for '{}'", f.name.0),
            ));
        }
    }
    Ok(())
}

pub(super) fn require(expr: &Expr, span: Span, message: &str) -> Result<()> {
    match evaluate(expr, span, true, &mut no_locals)? {
        Constant::Bool(true) => Ok(()),
        Constant::Bool(false) => Err((span, message.to_owned())),
        Constant::Int(_) => Err((span, "expected a compile-time boolean".into())),
    }
}

fn evaluate(
    expr: &Expr,
    span: Span,
    active: bool,
    local: &mut dyn FnMut(&Name) -> Result<Constant>,
) -> Result<Constant> {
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
        Expr::Local(name) => local(name)?,
        Expr::Boolean(b) => Bool(*b),
        Expr::Number(n) => Int(i64::try_from(*n).map_err(|_| arithmetic())?),
        Expr::Unary(Not, a) => {
            let Bool(x) = evaluate(a, span, active, local)? else {
                return Err(invalid());
            };
            Bool(!x)
        }
        Expr::Unary(Neg, a) => {
            if matches!(**a, Expr::Number(n) if n == 1 << 63) {
                return Ok(Int(i64::MIN));
            }
            let Int(x) = evaluate(a, span, active, local)? else {
                return Err(invalid());
            };
            Int(if active {
                x.checked_neg().ok_or_else(arithmetic)?
            } else {
                0
            })
        }
        Expr::Binary(op, a, b) => {
            let left = evaluate(a, span, active, local)?;
            // Type-check both sides, but skip arithmetic traps on a short-circuited path.
            let skip = matches!((op, &left), (And, Bool(false)) | (Or, Bool(true)));
            let right = evaluate(b, span, active && !skip, local)?;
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
