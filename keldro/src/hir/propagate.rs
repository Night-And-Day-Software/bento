//! Lower branching expressions (propagation and indexing) into HIR actions.
//! An earlier operand must finish before the next operand branches.
//! Keeping that value in a slot also gives the failure path its usual cleanup.
use super::*;
use generics::parts;
use syntax::Arm;

fn contains(e: &Expr) -> bool {
    match e {
        Expr::Project(..) | Expr::Indexed(..) | Expr::Try(..) => true,
        Expr::Unary(_, a) | Expr::Cast(a, _) => contains(a),
        Expr::Binary(_, a, b) => contains(a) || contains(b),
        Expr::Call(_, args) => args.iter().any(contains),
        Expr::Record(_, fields) => fields.iter().any(|(_, e)| contains(e)),
        _ => false,
    }
}

impl Scope<'_> {
    pub(super) fn lower_statement(
        &mut self,
        stmt: &Statement,
        out: &mut Vec<Action>,
    ) -> Result<Option<Statement>> {
        use Statement::*;
        match stmt {
            IndexedCall(e) => {
                let mut call = e.clone();
                self.lower_expr(&mut call, out)?;
                let Expr::Call(n, args) = call else {
                    unreachable!()
                };
                return Ok(Some(Call(n, args)));
            }
            IndexedAssign(n, indices, op, value) => {
                let mut target = n.clone();
                // Check indices first, but reserve exclusive access only after
                // reading the RHS, so a[i] = a[j] works even when i == j.
                let mut loans = vec![];
                self.lower_indices(
                    &mut target,
                    indices.clone(),
                    Mode::Exclusive,
                    out,
                    &mut loans,
                )?;
                let mut value = value.clone();
                self.lower_expr(&mut value, out)?;
                let hint = Ty::parse(&self.place(&target)?.0);
                let (ty, mode, values) = self.typed(&value, n.1, hint)?;
                if mode != Mode::Owned {
                    return Err((n.1, "cannot rebind through an array index".into()));
                }
                let saved = self.temp(&ty, mode, n.1, Some(values), out)?;
                out.extend(loans);
                return Ok(Some(Assign(target, *op, Expr::Local(saved))));
            }
            Bind(_, _, _, Some(e))
            | Return(_, Some(e))
            | Print(_, e)
            | Assign(_, _, e)
            | If(e, ..)
            | Match(_, e, _)
                if contains(e) => {}
            Call(_, args) if args.iter().any(contains) => {}
            For(_, a, b, ..) if contains(a) || contains(b) => {}
            While(Some(e), body) if contains(e) => {
                // Reevaluate the test on every back edge, including continue.
                let mut inner = vec![If(e.clone(), vec![], vec![Jump(self.span, true)])];
                inner.extend_from_slice(body);
                return Ok(Some(While(None, inner)));
            }
            _ => return Ok(None),
        }
        let mut stmt = stmt.clone();
        match &mut stmt {
            Bind(_, _, _, Some(e))
            | Return(_, Some(e))
            | Print(_, e)
            | Assign(_, _, e)
            | If(e, ..)
            | Match(_, e, _) => self.lower_expr(e, out)?,
            Call(n, args) => self.lower_args(n, args, out)?,
            For(n, a, b, ..) => {
                self.lower_expr(a, out)?;
                if contains(b) {
                    self.save_operand(a, n.1, out)?;
                }
                self.lower_expr(b, out)?;
            }
            _ => unreachable!(),
        }
        Ok(Some(stmt))
    }

    fn temp(
        &mut self,
        ty: &str,
        mode: Mode,
        s: Span,
        values: Option<Vec<Value>>,
        out: &mut Vec<Action>,
    ) -> Result<Name> {
        let n = (format!("$try{}", self.slots.len()), s);
        let ids = self.bind(&n, &(ty.into(), s), mode, false)?;
        out.push(Action::Declare(ids.clone(), values.is_some()));
        if let Some(values) = values {
            out.push(Action::Set(ids, values, s));
        }
        Ok(n)
    }

    fn save_operand(&mut self, e: &mut Expr, s: Span, out: &mut Vec<Action>) -> Result<()> {
        // Literals have no observable effects and still need contextual typing.
        if matches!(
            e,
            Expr::Number(_) | Expr::Decimal(_) | Expr::Boolean(_) | Expr::Char(_) | Expr::String(_)
        ) {
            return Ok(());
        }
        let (ty, mode, values) = self.pack(e, s)?;
        let n = self.temp(&ty, mode, s, Some(values), out)?;
        *e = if mode == Mode::Owned {
            Expr::Local(n)
        } else {
            Expr::Borrow(n, mode)
        };
        Ok(())
    }

    fn lower_args(&mut self, n: &mut Name, args: &mut [Expr], out: &mut Vec<Action>) -> Result<()> {
        let Some(last) = args.iter().rposition(contains) else {
            return Ok(());
        };
        if let Some((prefix, method)) = n.0.rsplit_once('.')
            && self.types.contains_key(prefix.split('.').next().unwrap())
        {
            let mut receiver = if let Some((place, _, _)) = self.wrapping(n) {
                Expr::Local(place)
            } else {
                self.target(n)?
                    .1
                    .ok_or_else(|| (n.1, "expected receiver".into()))?
            };
            self.save_operand(&mut receiver, n.1, out)?;
            if let Expr::Local(name) | Expr::Borrow(name, _) = receiver {
                n.0 = format!("{}.{method}", name.0);
            }
        }
        for (i, arg) in args.iter_mut().enumerate().take(last + 1) {
            self.lower_expr(arg, out)?;
            if i < last {
                self.save_operand(arg, n.1, out)?;
            }
        }
        Ok(())
    }

    // The bootstrap ABI flattens aggregates into independent slots. Select a
    // loan with a balanced decision tree so the verifier joins all possible
    // origins. Never compute a pointer across unrelated stack slots.
    fn lower_indices(
        &mut self,
        n: &mut Name,
        indices: Vec<Expr>,
        mode: Mode,
        out: &mut Vec<Action>,
        loans: &mut Vec<Action>,
    ) -> Result<()> {
        let span = n.1;
        for mut index in indices {
            let (base, tail) = n.0.split_once(".#").unwrap();
            let (ty, _, _) = self.place(&(base.into(), span))?;
            let (kind, args) = parts(&ty);
            if !kind.starts_with("$array") {
                return Err((span, "indexing requires an array".into()));
            }
            let len = kind["$array".len()..]
                .parse::<usize>()
                .map_err(|_| (span, "invalid array length".to_owned()))?;
            if matches!(index,Expr::Unary(Op::Neg,ref e) if matches!(**e,Expr::Number(_))) {
                return Err((span, "array index out of bounds".into()));
            }
            self.lower_expr(&mut index, out)?;
            let (t, v) = self.scalar(&index, span)?;
            if !t.integer() {
                return Err((span, "array index must be an integer".into()));
            }
            let v = if t == Ty::Usize {
                v
            } else {
                Value::Cast(t, Ty::Usize, Box::new(v))
            };
            let key = self.temp("usize", Mode::Owned, span, Some(vec![v]), out)?;
            let slot = self.local(&key)?;
            let selected = self.temp(args[0], mode, span, None, out)?;
            let ids = self.cx.layouts[args[0]]
                .iter()
                .map(|(suffix, ..)| self.local(&(format!("{}{suffix}", selected.0), span)))
                .collect::<Result<Vec<_>>>()?;
            let mut leaves = Vec::new();
            for i in 0..len {
                let (_, _, values) =
                    self.pack(&Expr::Borrow((format!("{base}.${i}"), span), mode), span)?;
                leaves.push(Action::Pin(ids.clone(), values, span));
            }
            let less = |limit: usize| {
                Value::Binary(
                    Op::Lt,
                    Ty::Usize,
                    Box::new(Value::Local(slot, span)),
                    Box::new(Value::Literal(Ty::Usize, limit as u128)),
                )
            };
            fn select(
                mut leaves: Vec<Action>,
                start: usize,
                less: &impl Fn(usize) -> Value,
            ) -> Action {
                if leaves.len() == 1 {
                    return leaves.pop().unwrap();
                }
                let mid = leaves.len() / 2;
                let right = leaves.split_off(mid);
                Action::If(
                    less(start + mid),
                    vec![select(leaves, start, less)],
                    vec![select(right, start + mid, less)],
                )
            }
            out.push(Action::Check(
                less(len),
                vec![Action::Panic(Value::String(
                    "array index out of bounds".into(),
                ))],
                span,
            ));
            loans.push(select(leaves, 0, &less));
            n.0 = format!("{}{tail}", selected.0);
        }
        Ok(())
    }

    fn lower_expr(&mut self, e: &mut Expr, out: &mut Vec<Action>) -> Result<()> {
        match e {
            Expr::Project(base, path, indices) => {
                self.lower_expr(base, out)?;
                let (ty, mode, values) = self.pack(base, path.1)?;
                let mut target = self.temp(&ty, mode, path.1, Some(values), out)?;
                target.0.push_str(&path.0);
                let mut loans = vec![];
                self.lower_indices(
                    &mut target,
                    std::mem::take(indices),
                    Mode::Shared,
                    out,
                    &mut loans,
                )?;
                out.extend(loans);
                *e = Expr::Local(target);
            }
            Expr::Indexed(place, indices) => {
                let (n, mode) = match &mut **place {
                    Expr::Local(n) | Expr::Clone(n) => (n, Mode::Shared),
                    Expr::Borrow(n, m) => (n, *m),
                    Expr::Move(n) => {
                        return Err((n.1, "cannot move through a runtime index".into()));
                    }
                    Expr::Call(n, _) => {
                        let first = (n.0.replace(".#", ".$0"), n.1);
                        let mode = if self.wrapping(&first).is_some() {
                            Mode::Shared
                        } else if let Some(Expr::Borrow(_, Mode::Exclusive)) =
                            self.target(&first)?.1
                        {
                            Mode::Exclusive
                        } else {
                            Mode::Shared
                        };
                        (n, mode)
                    }
                    _ => unreachable!(),
                };
                let mut loans = vec![];
                self.lower_indices(n, std::mem::take(indices), mode, out, &mut loans)?;
                out.extend(loans);
                *e = *place.clone();
                self.lower_expr(e, out)?;
            }
            Expr::Try(inner, s) => {
                self.lower_expr(inner, out)?;
                *e = self.propagate(inner, *s, out)?;
            }
            Expr::Call(n, args) => self.lower_args(n, args, out)?,
            Expr::Record(_, fields) => {
                if let Some(last) = fields.iter().rposition(|(_, e)| contains(e)) {
                    for (i, (n, v)) in fields.iter_mut().enumerate().take(last + 1) {
                        self.lower_expr(v, out)?;
                        if i < last {
                            self.save_operand(v, n.1, out)?;
                        }
                    }
                }
            }
            Expr::Unary(_, a) | Expr::Cast(a, _) => self.lower_expr(a, out)?,
            Expr::Binary(op, a, b) => {
                self.lower_expr(a, out)?;
                if !contains(b) {
                    return Ok(());
                }
                if matches!(op, Op::And | Op::Or) {
                    let test = self.condition(a)?;
                    let name = self.temp("boolean", Mode::Owned, self.span, None, out)?;
                    let eval = self.block(&[Statement::Assign(name.clone(), None, *b.clone())])?;
                    let skip = self.block(&[Statement::Assign(
                        name.clone(),
                        None,
                        Expr::Boolean(*op == Op::Or),
                    )])?;
                    out.push(if *op == Op::And {
                        Action::If(test, eval, skip)
                    } else {
                        Action::If(test, skip, eval)
                    });
                    *e = Expr::Local(name);
                } else {
                    if matches!(op, Op::Eq | Op::Ne)
                        && let Expr::Local(n) = &**a
                        && self.place(n)?.0 == "string"
                    {
                        let borrowed = self.borrow(n, Mode::Shared)?;
                        **a = Expr::Local(self.temp(
                            "string",
                            Mode::Shared,
                            n.1,
                            Some(vec![borrowed]),
                            out,
                        )?);
                    } else {
                        self.save_operand(a, self.span, out)?;
                    }
                    self.lower_expr(b, out)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn propagate(&mut self, inner: &Expr, s: Span, out: &mut Vec<Action>) -> Result<Expr> {
        let (ty, mode, values) = self.pack(inner, s)?;
        if mode != Mode::Owned
            || matches!(inner,Expr::Local(n) if self.types.get(&n.0).is_some_and(|(_,m)|*m!=Mode::Owned))
        {
            return Err((s, "? requires an owned Option or Result".into()));
        }
        let (kind, args) = parts(&ty);
        let target = self
            .record
            .as_deref()
            .filter(|_| self.output == Mode::Owned)
            .unwrap_or("");
        let (outer, ret) = parts(target);
        if !matches!(kind, "Option" | "Result") || kind != outer {
            return Err((s, format!("? on {ty} requires a function returning {kind}")));
        }
        let value = (format!("$value{}", self.slots.len()), s);
        let error = (format!("$error{}", self.slots.len()), s);
        let (ok, fail, bindings, returned) = if kind == "Result" {
            if args[1] != ret[1] {
                return Err((
                    s,
                    format!("? cannot propagate error {} as {}", args[1], ret[1]),
                ));
            }
            (
                "Ok",
                "Err",
                vec![error.clone()],
                Expr::Call((format!("{target}.Err"), s), vec![Expr::Local(error)]),
            )
        } else {
            (
                "Some",
                "None",
                vec![],
                Expr::Local((format!("{target}.None"), s)),
            )
        };
        let name = self.temp(args[0], Mode::Owned, s, None, out)?;
        let arms = [
            Arm {
                variant: (ok.into(), s),
                bindings: vec![value.clone()],
                body: vec![Statement::Assign(name.clone(), None, Expr::Local(value))],
            },
            Arm {
                variant: (fail.into(), s),
                bindings,
                body: vec![Statement::Return(s, Some(returned))],
            },
        ];
        out.push(self.match_packed(s, (ty, mode, values), &arms)?);
        Ok(Expr::Local(name))
    }
}
