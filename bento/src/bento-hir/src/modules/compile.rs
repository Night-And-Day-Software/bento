//! Try each precondition with the arguments available at this call.
//! Unknown values require a runtime check. Invalid expressions remain errors.
use super::*;

#[derive(Clone, Copy)]
pub(crate) enum Constant {
    Unknown,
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
fn depends_on_parameters(expr: &Expr, span: Span, params: &[(Name, Annotation)]) -> Result<bool> {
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

// Restrict folding to the operations and types implemented below. Other
// pure expressions go through the ordinary contract type checker.
fn supported(expr: &Expr, local: &dyn Fn(&Name) -> bool) -> bool {
    match expr {
        Expr::Boolean(_) | Expr::Number(_) => true,
        Expr::Local(n) => local(n),
        Expr::Unary(Op::Not | Op::Neg, a) => supported(a, local),
        Expr::Binary(op, a, b)
            if op.comparison()
                || matches!(
                    op,
                    Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem | Op::And | Op::Or
                ) =>
        {
            supported(a, local) && supported(b, local)
        }
        _ => false,
    }
}

fn foldable(expr: &Expr, params: &[(Name, Annotation)]) -> bool {
    supported(expr, &|n| {
        params.iter().any(|(p, t)| {
            n.0 == p.0
                && t.mode == Mode::Owned
                && matches!(Ty::parse(&t.name.0), Some(Ty::Int | Ty::Boolean))
        })
    })
}

impl Scope<'_> {
    pub(crate) fn constant(&self, expr: &Expr, site: Span) -> Result<Constant> {
        let lookup = |n: &Name| {
            self.locals
                .get(&n.0)
                .and_then(|id| self.constants.get(id))
                .copied()
        };
        if !supported(expr, &|n| lookup(n).is_some()) {
            return Ok(Constant::Unknown);
        }
        evaluate(expr, site, true, &mut |n| {
            Ok(lookup(n).unwrap_or(Constant::Unknown))
        })
    }
}

pub(crate) fn failure(name: &str) -> String {
    format!(
        "compile.prevent: proof failed for '{}'",
        name.rsplit('#').next().unwrap()
    )
}

pub(super) fn prepare(f: &mut syntax::Function) -> Result<()> {
    let Statement::Proof(site, conditions, handler) = &mut f.body[0] else {
        unreachable!()
    };
    let mut runtime = vec![];
    let mut before = vec![];
    let mut specialize = false;
    for (expr, span) in std::mem::take(conditions) {
        if contracts::mentions_result(&expr, span)? {
            runtime.push((expr, span));
            continue;
        }
        if foldable(&expr, &f.params) {
            if !depends_on_parameters(&expr, span, &f.params)? {
                require(&expr, span, "compile.prevent: proof failed")?;
                continue;
            }
            specialize = true;
        }
        before.push((expr, span));
    }
    if specialize {
        f.hybrid_conditions = before;
    } else {
        runtime.extend(before);
    }
    if runtime.is_empty() {
        f.body[0] = Statement::Block(vec![]);
    } else {
        *conditions = runtime;
        *handler = vec![Statement::Call(
            ("panic".into(), *site),
            vec![Expr::String(failure(&f.name.0))],
        )];
    }
    Ok(())
}

pub(crate) fn check_call(
    scope: &Scope<'_>,
    f: &syntax::Function,
    args: &[&Expr],
    site: Span,
) -> Result<Vec<usize>> {
    let mut pending = vec![];
    for (index, (condition, _)) in f.hybrid_conditions.iter().enumerate() {
        if !foldable(condition, &f.params) {
            pending.push(index);
            continue;
        }
        let value = evaluate(condition, site, true, &mut |name| {
            let Some((_, arg)) = f.params.iter().zip(args).find(|((p, _), _)| p.0 == name.0) else {
                return Err((site, format!("missing proof argument '{}'", name.0)));
            };
            scope.constant(arg, site)
        })?;
        match value {
            Constant::Bool(true) => {}
            Constant::Unknown => pending.push(index),
            _ => {
                return Err((site, failure(&f.name.0)));
            }
        }
    }
    Ok(pending)
}

pub(super) fn require(expr: &Expr, span: Span, message: &str) -> Result<()> {
    match evaluate(expr, span, true, &mut no_locals)? {
        Constant::Bool(true) => Ok(()),
        Constant::Bool(false) => Err((span, message.to_owned())),
        Constant::Int(_) | Constant::Unknown => {
            Err((span, "expected a compile-time boolean".into()))
        }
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
        Expr::Unary(Not, a) => match evaluate(a, span, active, local)? {
            Bool(x) => Bool(!x),
            Unknown => Unknown,
            _ => return Err(invalid()),
        },
        Expr::Unary(Neg, a) => {
            if matches!(**a, Expr::Number(n) if n == 1 << 63) {
                return Ok(Int(i64::MIN));
            }
            let x = match evaluate(a, span, active, local)? {
                Int(x) => x,
                Unknown => return Ok(Unknown),
                _ => return Err(invalid()),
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
            // When the left side is unknown, the right side might never run.
            if matches!(left, Unknown) && matches!(op, And | Or) {
                return Ok(Unknown);
            }
            let right = evaluate(b, span, active && !skip, local)?;
            match (left, op, right) {
                (Bool(x), _, Unknown) if skip => Bool(x),
                (Unknown, _, _) | (_, _, Unknown) => Unknown,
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
