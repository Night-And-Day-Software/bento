//! Resolve contracts against parameters, before exposing any body locals.
use super::*;

// Visit both sides even when the left already mentions the result. Purity is
// checked statically, including operands that may short-circuit at runtime.
pub(super) fn mentions_result(e: &Expr, span: Span) -> Result<bool> {
    match e {
        Expr::Local((name, _)) => Ok(name == "result" || name.starts_with("result.")),
        Expr::Number(_)
        | Expr::Decimal(_)
        | Expr::Char(_)
        | Expr::Boolean(_)
        | Expr::CString(_)
        | Expr::String(_) => Ok(false),
        Expr::Unary(_, v) | Expr::Cast(v, _) => mentions_result(v, span),
        Expr::Binary(_, a, b) => Ok(mentions_result(a, span)? | mentions_result(b, span)?),
        Expr::Project(..)
        | Expr::Indexed(..)
        | Expr::Try(..)
        | Expr::Call(..)
        | Expr::Move(_)
        | Expr::Borrow(..)
        | Expr::Clone(_)
        | Expr::Record(..) => Err((span, "proof conditions must be side-effect-free".into())),
    }
}

impl Scope<'_> {
    pub(super) fn function_body(&mut self, f: &syntax::Function) -> Result<Vec<Action>> {
        let [Statement::Proof(span, conditions, handler), statements @ ..] = f.body.as_slice()
        else {
            return self.block(&f.body);
        };
        let mut before = vec![];
        let mut after = vec![];
        for (expr, s) in conditions {
            if mentions_result(expr, *s)? {
                after.push((expr, *s))
            } else {
                before.push((expr, *s))
            }
        }
        let failure = self.block(handler)?;
        let mut actions = vec![];
        if !before.is_empty() {
            actions.push(self.check_conditions(before, &failure, *span)?);
        }
        let mut body = self.block(statements)?;
        if let Some(&(_, s)) = after.first() {
            let ty = f
                .result
                .as_ref()
                .ok_or_else(|| (s, "result requires a function returning a value".into()))?;
            let name = ("result".to_owned(), s);
            let ids = self.bind(&name, &ty.name, ty.mode, false)?;
            let check = self.check_conditions(after, &failure, *span)?;
            let success = self.block(&[Statement::Return(s, Some(Expr::Local(name)))])?;
            if !guard_returns(&mut body, &ids, &check, &success, s) {
                return Err((s, "postcondition requires a return value".into()));
            }
        }
        actions.extend(body);
        Ok(actions)
    }

    fn check_conditions(
        &self,
        conditions: Vec<(&Expr, Span)>,
        failure: &[Action],
        span: Span,
    ) -> Result<Action> {
        let mut combined = None;
        for (expr, s) in conditions {
            let (ty, v) = self.scalar(expr, s)?;
            expect(Ty::Boolean, ty, s)?;
            combined = Some(match combined {
                None => v,
                Some(prev) => Value::Binary(Op::And, Ty::Boolean, Box::new(prev), Box::new(v)),
            });
        }
        Ok(Action::Check(combined.unwrap(), failure.to_vec(), span))
    }
}

// The candidate lives in ordinary slots so the verifier checks moves, loans
// and destruction on both exits. Never rewrite returns inside the fallback.
fn guard_returns(
    body: &mut [Action],
    ids: &[usize],
    check: &Action,
    success: &[Action],
    span: Span,
) -> bool {
    let mut found = false;
    for action in body {
        let (values, s) = match action {
            Action::Return(v @ Some(_), s) => (vec![v.take().unwrap()], *s),
            Action::ReturnRecord(fields) => (std::mem::take(fields), span),
            Action::If(_, yes, no) => {
                found |= guard_returns(yes, ids, check, success, span);
                found |= guard_returns(no, ids, check, success, span);
                continue;
            }
            Action::Block(inner) | Action::Loop(_, inner, _) => {
                found |= guard_returns(inner, ids, check, success, span);
                continue;
            }
            _ => continue,
        };
        let mut guarded = vec![
            Action::Declare(ids.to_vec(), true),
            Action::Set(ids.to_vec(), values, s),
            check.clone(),
        ];
        guarded.extend_from_slice(success);
        *action = Action::Block(guarded);
        found = true;
    }
    found
}
