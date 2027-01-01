//! Enums use a private tag followed by disjoint, flattened variant payloads.
//! Only a matching arm can project a payload. No source name contains '$'.
use super::*;

pub(super) fn validate(p: &syntax::Program, layouts: &HashMap<String, Layout>) -> Result<()> {
    fn has_drop(p: &syntax::Program, name: &str) -> bool {
        p.records
            .iter()
            .find(|r| r.name.0 == name)
            .is_some_and(|r| {
                r.destructor.is_some() || r.fields.iter().any(|f| has_drop(p, &f.annotation.name.0))
            })
    }
    for r in &p.records {
        if let ("Box" | "List", args) = generics::parts(&r.name.0)
            && r.fields
                .first()
                .is_some_and(|f| f.annotation.name.0 == "$heap")
        {
            let item = args[0];
            if layouts[item].iter().any(|f| f.2 != Mode::Owned) || has_drop(p, item) {
                return Err((
                    r.name.1,
                    "heap elements must be owned and cannot contain custom destructors".into(),
                ));
            }
        }
        if r.variants.is_empty() {
            continue;
        }
        let mut names = HashSet::new();
        for v in &r.variants {
            if v.name.0 == "_" {
                return Err((v.name.1, "_ is reserved for wildcard patterns".into()));
            }
            if !names.insert(&v.name.0) {
                return Err((v.name.1, "duplicate enum variant".into()));
            }
        }
        if layouts[&r.name.0].iter().any(|f| f.2 != Mode::Owned) || has_drop(p, &r.name.0) {
            if generics::is_callable(&r.name.0) {
                return Err((
                    r.name.1,
                    "fn captures must be owned and cannot contain custom destructors".into(),
                ));
            }
            return Err((
                r.name.1,
                "enum payloads must be owned and cannot contain custom destructors".into(),
            ));
        }
    }
    Ok(())
}

type Packed = (String, Mode, Vec<Value>);
impl Scope<'_> {
    pub(super) fn constructor(&self, e: &Expr) -> Result<Option<Packed>> {
        let (name, args) = match e {
            Expr::Local(n) => (n, &[][..]),
            Expr::Call(n, args) => (n, args.as_slice()),
            _ => return Ok(None),
        };
        let (prefix, variant) = name
            .0
            .split_once('.')
            .map_or((None, name.0.as_str()), |(p, v)| (Some(p), v));
        if self.types.contains_key(prefix.unwrap_or(variant))
            || self.cx.functions.contains_key(&name.0)
        {
            return Ok(None);
        }
        let mut matches = self
            .cx
            .program
            .records
            .iter()
            .filter(|r| prefix.map_or_else(|| !r.name.0.starts_with('#'), |p| p == r.name.0))
            .filter_map(|r| {
                r.variants
                    .iter()
                    .enumerate()
                    .find(|(_, v)| v.name.0 == variant)
                    .map(|(tag, v)| (r, tag, v))
            });
        let Some((r, tag, v)) = matches.next() else {
            if prefix.is_some_and(|p| {
                self.cx
                    .program
                    .records
                    .iter()
                    .any(|r| r.name.0 == p && !r.variants.is_empty())
            }) {
                return Err((name.1, format!("unknown enum variant '{}'", name.0)));
            }
            return Ok(None);
        };
        if matches.next().is_some() {
            return Err((
                name.1,
                "ambiguous variant, qualify it with the enum name".into(),
            ));
        }
        if args.len() != v.fields.len() {
            return Err((
                name.1,
                format!("variant '{}' expects {} arguments", variant, v.fields.len()),
            ));
        }
        let mut values = vec![Value::Literal(Ty::Int, tag as u128)];
        for (i, field) in r.fields.iter().enumerate().skip(1) {
            let ty = &field.annotation.name.0;
            if v.fields.contains(&i) {
                let (actual, mode, pack) =
                    self.typed(&args[i - v.fields.start], name.1, Ty::parse(ty))?;
                if &actual != ty || mode != Mode::Owned {
                    return Err((
                        name.1,
                        format!("expected owned {ty} for variant payload, found {actual}"),
                    ));
                }
                values.extend(pack)
            } else {
                // Null owners use the same drop flag as a moved string.
                for (_, t, ..) in &self.cx.layouts[ty] {
                    values.push(match t {
                        t if t.is_owner() => Value::InactiveOwner(*t),
                        Ty::Boolean => Value::Boolean(false),
                        _ => Value::Literal(*t, 0),
                    });
                }
            }
        }
        Ok(Some((r.name.0.clone(), Mode::Owned, values)))
    }

    pub(super) fn match_enum(&mut self, s: Span, e: &Expr, arms: &[syntax::Arm]) -> Result<Action> {
        // Reborrow a reference parameter instead of taking its owned payload.
        let borrowed;
        let e = if let Expr::Local(n) = e
            && let Some((_, mode)) = self.types.get(&n.0)
            && *mode != Mode::Owned
        {
            borrowed = Expr::Borrow(n.clone(), *mode);
            &borrowed
        } else {
            e
        };
        let packed = self.pack(e, s)?;
        self.match_packed(s, packed, arms)
    }

    pub(super) fn match_packed(
        &mut self,
        s: Span,
        (ty, mode, values): Packed,
        arms: &[syntax::Arm],
    ) -> Result<Action> {
        let r = self
            .cx
            .program
            .records
            .iter()
            .find(|r| r.name.0 == ty && !r.variants.is_empty())
            .ok_or_else(|| (s, "match expects an enum value".into()))?;
        let saved = (self.locals.clone(), self.types.clone());
        let temp = (format!("$match{}", self.slots.len()), s);
        let ids = self.bind(&temp, &r.name, mode, false)?;
        let tag = ids[0];
        let mut branches = vec![];
        let mut seen = HashSet::new();
        let mut wildcard = false;
        for arm in arms {
            let (pattern, span) = &arm.variant;
            if wildcard || seen.len() == r.variants.len() {
                return Err((*span, "unreachable case".into()));
            }
            if pattern == "_" {
                if !arm.bindings.is_empty() {
                    return Err((*span, "wildcard cannot bind payloads".into()));
                }
                wildcard = true;
                branches.push((0, self.block(&arm.body)?));
                continue;
            }
            let variant = pattern.strip_prefix(&format!("{ty}.")).unwrap_or(pattern);
            let (index, v) = r
                .variants
                .iter()
                .enumerate()
                .find(|(_, v)| v.name.0 == variant)
                .ok_or_else(|| (*span, format!("unknown variant '{pattern}' for {ty}")))?;
            if !seen.insert(index) {
                return Err((*span, format!("duplicate case '{pattern}'")));
            }
            if v.fields.len() != arm.bindings.len() {
                return Err((
                    *span,
                    format!("case '{pattern}' expects {} bindings", v.fields.len()),
                ));
            }
            let outer = (self.locals.clone(), self.types.clone());
            let mut actions = vec![];
            for (name, field) in arm.bindings.iter().zip(&r.fields[v.fields.clone()]) {
                if name.0 == "_" {
                    continue;
                }
                let path = (format!("{}.{}", temp.0, field.name.0), name.1);
                let projection = if mode == Mode::Owned {
                    Expr::Local(path)
                } else {
                    Expr::Borrow(path, mode)
                };
                let (_, _, values) = self.pack(&projection, name.1)?;
                let slots = self.bind(name, &field.annotation.name, mode, false)?;
                actions.push(Action::Declare(slots.clone(), true));
                actions.push(Action::Set(slots, values, name.1));
            }
            actions.extend(self.block(&arm.body)?);
            (self.locals, self.types) = outer;
            branches.push((index, actions));
        }
        if !wildcard && seen.len() != r.variants.len() {
            let missing = r
                .variants
                .iter()
                .enumerate()
                .filter(|(i, _)| !seen.contains(i))
                .map(|(_, v)| v.name.0.as_str())
                .collect::<Vec<_>>();
            return Err((
                s,
                format!("non-exhaustive match, missing {}", missing.join(", ")),
            ));
        }
        // Exhaustiveness lets the final arm be unconditional. This preserves
        // definite initialization and all-path return checks through the join.
        let (_, mut tail) = branches.pop().unwrap();
        for (index, body) in branches.into_iter().rev() {
            let test = Value::Binary(
                Op::Eq,
                Ty::Int,
                Box::new(Value::Local(tag, s)),
                Box::new(Value::Literal(Ty::Int, index as u128)),
            );
            tail = vec![Action::If(test, body, tail)];
        }
        (self.locals, self.types) = saved;
        Ok(Action::Block(vec![
            Action::Declare(ids.clone(), true),
            Action::Set(ids, values, s),
            Action::Block(tail),
        ]))
    }
}
