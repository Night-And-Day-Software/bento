//! Specialize source declarations before computing layouts. All concrete bodies
//! still pass through ordinary HIR checking and the MIR ownership verifier.
use super::*;
use syntax::{Program, TypeParam};

type Types = HashMap<String, String>;

fn parts(name: &str) -> (&str, Vec<&str>) {
    let Some((base, rest)) = name.split_once('<') else {
        return (name, vec![]);
    };
    let mut depth = 0;
    let args = rest
        .strip_suffix('>')
        .unwrap_or(rest)
        .split(|c| {
            match c {
                '<' => depth += 1,
                '>' => depth -= 1,
                ',' => return depth == 0,
                _ => {}
            }
            false
        })
        .collect();
    (base, args)
}

fn apply(base: &str, args: &[String]) -> String {
    if args.is_empty() {
        base.into()
    } else {
        format!("{base}<{}>", args.join(","))
    }
}

fn substitute(name: &str, types: &Types) -> String {
    let (base, args) = parts(name);
    if args.is_empty() {
        return types.get(base).cloned().unwrap_or_else(|| base.into());
    }
    apply(
        base,
        &args
            .iter()
            .map(|a| substitute(a, types))
            .collect::<Vec<_>>(),
    )
}

fn signature(
    f: &syntax::Function,
    owner: &str,
) -> Vec<(String, Mode, Option<String>, Vec<String>)> {
    let types = Types::from([("Self".into(), owner.into())]);
    f.params
        .iter()
        .map(|(_, t)| t)
        .chain(&f.result)
        .map(|t| {
            (
                substitute(&t.name.0, &types),
                t.mode,
                t.lifetime.as_ref().map(|n| n.0.clone()),
                t.args.iter().map(|n| n.0.clone()).collect(),
            )
        })
        .collect()
}

// Check type names and arity even for templates that have no call sites.
fn check_type(
    p: &Program,
    name: &str,
    span: Span,
    params: &[TypeParam],
    has_self: bool,
) -> Result<()> {
    let (base, args) = parts(name);
    let count = if Ty::parse(base).is_some()
        || (has_self && base == "Self")
        || params.iter().any(|(n, _)| n.0 == base)
    {
        0
    } else {
        p.records
            .iter()
            .find(|r| r.name.0 == base)
            .ok_or_else(|| (span, format!("unknown type '{base}'")))?
            .generics
            .len()
    };
    if count != args.len() {
        return Err((
            span,
            format!(
                "expected {count} type arguments for {base}, got {}",
                args.len()
            ),
        ));
    }
    for arg in args {
        check_type(p, arg, span, params, has_self)?;
    }
    Ok(())
}

fn validate(p: &Program) -> Result<()> {
    let mut traits = HashMap::new();
    for tr in &p.traits {
        if traits.insert(&tr.name.0, tr).is_some()
            || p.records.iter().any(|r| r.name.0 == tr.name.0)
            || Ty::parse(&tr.name.0).is_some()
            || matches!(
                tr.name.0.as_str(),
                "Self" | "number" | "i64" | "void" | "never"
            )
        {
            return Err((tr.name.1, "duplicate trait or type".into()));
        }
        let mut seen = HashSet::new();
        for m in &tr.methods {
            for t in m.params.iter().map(|(_, t)| t).chain(&m.result) {
                check_type(p, &t.name.0, t.name.1, &[], true)?;
                if t.lifetime.is_some() || !t.args.is_empty() {
                    return Err((t.name.1, "trait signatures require elided lifetimes".into()));
                }
            }
            if !seen.insert(&m.name.0) {
                return Err((m.name.1, "duplicate trait method".into()));
            }
            if !matches!(m.params.first(),Some((n,t)) if n.0=="self" && t.name.0=="Self")
                || !m.generics.is_empty()
                || !m.lifetimes.is_empty()
            {
                return Err((
                    m.name.1,
                    "trait methods require a Self receiver and no generic parameters".into(),
                ));
            }
        }
    }
    let mut records = HashSet::new();
    for r in &p.records {
        if !records.insert(&r.name.0) {
            return Err((r.name.1, "duplicate record".into()));
        }
        for field in &r.fields {
            let n = &field.annotation.name;
            check_type(p, &n.0, n.1, &r.generics, false)?;
        }
        let mut seen = HashSet::new();
        for (name, span) in &r.implements {
            if !seen.insert(name) {
                return Err((*span, "duplicate trait implementation".into()));
            }
            let tr = traits
                .get(name)
                .ok_or_else(|| (*span, format!("unknown trait '{name}'")))?;
            for m in &tr.methods {
                let key = format!("{}.{}", r.name.0, m.name.0);
                let Some(f) = p.functions.iter().find(|f| f.name.0 == key) else {
                    return Err((*span, format!("missing method '{key}' required by {name}")));
                };
                if !f.public
                    || f.params.first().is_none_or(|(n, _)| n.0 != "self")
                    || f.never != m.never
                    || f.params.len() != m.params.len()
                    || !f.lifetimes.is_empty()
                    || signature(f, &r.name.0) != signature(m, &r.name.0)
                {
                    return Err((
                        f.name.1,
                        format!("expected public method '{key}' matching trait {name}"),
                    ));
                }
            }
        }
    }
    let mut functions = HashSet::new();
    for f in &p.functions {
        let params = f
            .owner
            .as_ref()
            .and_then(|owner| p.records.iter().find(|r| &r.name.0 == owner))
            .map_or(&f.generics, |r| &r.generics);
        for t in f.params.iter().map(|(_, t)| t).chain(&f.result) {
            check_type(p, &t.name.0, t.name.1, params, f.owner.is_some())?;
        }
        if !functions.insert(&f.name.0) {
            return Err((f.name.1, "duplicate function".into()));
        }
        if !f.generics.is_empty()
            && (f.owner.is_some() || matches!(f.name.0.as_str(), "main" | "panic"))
        {
            return Err((
                f.name.1,
                "only ordinary free functions can declare type parameters".into(),
            ));
        }
    }
    for params in p
        .functions
        .iter()
        .map(|f| &f.generics)
        .chain(p.records.iter().map(|r| &r.generics))
    {
        let mut seen = HashSet::new();
        for ((n, s), bound) in params {
            if !seen.insert(n)
                || Ty::parse(n).is_some()
                || matches!(n.as_str(), "Self" | "i64" | "number" | "void" | "never")
                || records.contains(n)
                || traits.contains_key(n)
            {
                return Err((*s, format!("duplicate or reserved type parameter '{n}'")));
            }
            if let Some((b, s)) = bound
                && !traits.contains_key(b)
            {
                return Err((*s, format!("unknown trait '{b}'")));
            }
        }
    }
    Ok(())
}

struct Expansion<'a> {
    source: &'a Program,
    out: Program,
    pending: Vec<Types>,
    instances: HashSet<String>,
}

pub(super) fn expand(p: &Program) -> Result<Option<Program>> {
    if p.traits.is_empty()
        && p.records
            .iter()
            .all(|r| r.generics.is_empty() && r.implements.is_empty())
        && p.functions.iter().all(|f| f.generics.is_empty())
    {
        return Ok(None);
    }
    validate(p)?;
    let mut cx = Expansion {
        source: p,
        out: Program {
            io: p.io,
            traits: vec![],
            records: vec![],
            functions: vec![],
        },
        pending: vec![],
        instances: HashSet::new(),
    };
    for r in &p.records {
        if r.generics.is_empty() {
            cx.ensure(&r.name.0, r.name.1)?;
        }
    }
    for f in &p.functions {
        if f.owner.is_none() && f.generics.is_empty() {
            cx.enqueue(f.clone(), Types::new())?;
        }
    }
    // New calls can append further instances. Reserve indices before expanding
    // bodies so recursive calls and destructors retain stable function IDs.
    let mut i = 0;
    while i < cx.out.functions.len() {
        let mut body = std::mem::take(&mut cx.out.functions[i].body);
        let f = &cx.out.functions[i];
        let locals = f
            .params
            .iter()
            .map(|(n, t)| (n.0.clone(), t.name.0.clone()))
            .collect();
        let types = std::mem::take(&mut cx.pending[i]);
        let result = f.result.as_ref().map(|t| t.name.0.clone());
        cx.block(&mut body, locals, &types, result.as_deref())?;
        cx.out.functions[i].body = body;
        i += 1;
    }
    Ok(Some(cx.out))
}

impl Expansion<'_> {
    fn bindings(&mut self, params: &[TypeParam], args: &[&str], span: Span) -> Result<Types> {
        if params.len() != args.len() {
            return Err((
                span,
                format!(
                    "expected {} type arguments, got {}",
                    params.len(),
                    args.len()
                ),
            ));
        }
        let mut types = Types::new();
        for ((param, bound), &arg) in params.iter().zip(args) {
            self.ensure(arg, span)?;
            if let Some((b, _)) = bound
                && !self
                    .out
                    .records
                    .iter()
                    .any(|r| r.name.0 == arg && r.implements.iter().any(|n| &n.0 == b))
            {
                return Err((span, format!("type '{arg}' does not implement trait '{b}'")));
            }
            types.insert(param.0.clone(), arg.to_owned());
        }
        Ok(types)
    }

    fn ensure(&mut self, name: &str, span: Span) -> Result<()> {
        if Ty::parse(name).is_some() || self.out.records.iter().any(|r| r.name.0 == name) {
            return Ok(());
        }
        if name.len() > 4096 || name.matches('<').count() > 64 {
            return Err((span, "generic type expansion limit exceeded".into()));
        }
        let (base, args) = parts(name);
        let Some(template) = self.source.records.iter().find(|r| r.name.0 == base) else {
            return Err((span, format!("unknown type '{name}'")));
        };
        let mut types = self.bindings(&template.generics, &args, span)?;
        types.insert("Self".into(), name.into());
        let mut r = template.clone();
        r.name.0 = name.into();
        r.generics.clear();
        r.destructor = None;
        for field in &mut r.fields {
            let n = &mut field.annotation.name;
            n.0 = substitute(&n.0, &types);
        }
        let index = self.out.records.len();
        self.out.records.push(r);
        for field in &template.fields {
            let n = &field.annotation.name;
            self.ensure(&substitute(&n.0, &types), n.1)?;
        }
        for method in self
            .source
            .functions
            .iter()
            .filter(|f| f.owner.as_deref() == Some(base))
        {
            let mut f = method.clone();
            f.owner = Some(name.into());
            f.name.0 = format!("{name}.{}", method.name.0.split_once('.').unwrap().1);
            let drop = f.name.0.ends_with(".drop");
            let id = self.enqueue(f, types.clone())?;
            if drop {
                self.out.records[index].destructor = Some(id)
            }
        }
        Ok(())
    }

    fn enqueue(&mut self, mut f: syntax::Function, types: Types) -> Result<usize> {
        for (_, t) in &mut f.params {
            t.name.0 = substitute(&t.name.0, &types);
        }
        if let Some(t) = &mut f.result {
            t.name.0 = substitute(&t.name.0, &types);
        }
        f.generics.clear();
        let id = self.out.functions.len();
        self.out.functions.push(f);
        self.pending.push(types);
        let annotations = self.out.functions[id]
            .params
            .iter()
            .map(|(_, t)| t.name.clone())
            .chain(self.out.functions[id].result.iter().map(|t| t.name.clone()))
            .collect::<Vec<_>>();
        for n in annotations {
            self.ensure(&n.0, n.1)?;
        }
        Ok(id)
    }

    fn place(&self, name: &str, locals: &Types) -> Option<String> {
        let mut path = name.split('.');
        let mut ty = locals.get(path.next()?)?.clone();
        for part in path {
            let r = self.out.records.iter().find(|r| r.name.0 == ty)?;
            ty = r
                .fields
                .iter()
                .find(|f| f.name.0 == part)?
                .annotation
                .name
                .0
                .clone();
        }
        Some(ty)
    }

    fn infer(
        &mut self,
        base: &str,
        params: &[TypeParam],
        pairs: &[(&str, &str)],
        span: Span,
    ) -> Result<String> {
        fn unify(
            formal: &str,
            actual: &str,
            params: &[TypeParam],
            found: &mut Types,
            span: Span,
        ) -> Result<()> {
            if params.iter().any(|(p, _)| p.0 == formal) {
                if let Some(prev) = found.insert(formal.into(), actual.into())
                    && prev != actual
                {
                    return Err((
                        span,
                        format!("conflicting types for {formal}: {prev} and {actual}"),
                    ));
                }
            } else {
                let (left, fs) = parts(formal);
                let (right, ts) = parts(actual);
                if left == right {
                    for (f, t) in fs.into_iter().zip(ts) {
                        unify(f, t, params, found, span)?;
                    }
                }
            }
            Ok(())
        }
        let mut found = Types::new();
        for &(formal, actual) in pairs {
            unify(formal, actual, params, &mut found, span)?;
        }
        let args = params
            .iter()
            .map(|(n, _)| {
                found
                    .remove(&n.0)
                    .ok_or_else(|| (span, format!("cannot infer type parameter '{}'", n.0)))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(apply(base, &args))
    }

    fn call(
        &mut self,
        n: &mut Name,
        args: &mut [Expr],
        locals: &Types,
        types: &Types,
        hint: Option<&str>,
    ) -> Result<Option<String>> {
        let actual = args
            .iter_mut()
            .map(|a| self.expr(a, locals, types, None))
            .collect::<Result<Vec<_>>>()?;
        if let Some((prefix, method)) = n.0.rsplit_once('.') {
            if let Some(ty) = self.place(prefix, locals) {
                if method.starts_with("wrapping_") {
                    return Ok(Some(ty));
                }
                let key = format!("{ty}.{method}");
                return Ok(self
                    .out
                    .functions
                    .iter()
                    .find(|f| f.name.0 == key)
                    .and_then(|f| f.result.as_ref())
                    .map(|t| t.name.0.clone()));
            }
            let mut owner = substitute(prefix, types);
            if let Some(r) = self.source.records.iter().find(|r| r.name.0 == owner)
                && !r.generics.is_empty()
            {
                if let Some(expected) = hint.filter(|h| parts(h).0 == owner) {
                    owner = expected.into()
                } else {
                    let fields = if let Some(v) = r.variants.iter().find(|v| v.name.0 == method) {
                        r.fields[v.fields.clone()]
                            .iter()
                            .map(|f| &f.annotation)
                            .collect::<Vec<_>>()
                    } else {
                        self.source
                            .functions
                            .iter()
                            .find(|f| f.name.0 == n.0)
                            .map(|f| f.params.iter().map(|(_, t)| t).collect())
                            .unwrap_or_default()
                    };
                    let pairs = fields
                        .iter()
                        .zip(&actual)
                        .filter_map(|(t, a)| Some((t.name.0.as_str(), a.as_deref()?)))
                        .collect::<Vec<_>>();
                    owner = self.infer(&owner, &r.generics, &pairs, n.1)?;
                }
            }
            self.ensure(&owner, n.1)?;
            let key = format!("{owner}.{method}");
            n.0 = key.clone();
            if self
                .out
                .records
                .iter()
                .any(|r| r.name.0 == owner && !r.variants.is_empty())
            {
                return Ok(Some(owner));
            }
            return Ok(self
                .out
                .functions
                .iter()
                .find(|f| f.name.0 == key)
                .and_then(|f| f.result.as_ref())
                .map(|t| t.name.0.clone()));
        }
        let (base, explicit) = parts(&n.0);
        let Some(f) = self.source.functions.iter().find(|f| f.name.0 == base) else {
            return self.variant(n, &actual, hint);
        };
        if f.generics.is_empty() && explicit.is_empty() {
            return Ok(f.result.as_ref().map(|t| t.name.0.clone()));
        }
        let key = if explicit.is_empty() {
            let mut pairs = f
                .params
                .iter()
                .zip(&actual)
                .filter_map(|((_, t), a)| Some((t.name.0.as_str(), a.as_deref()?)))
                .collect::<Vec<_>>();
            if let (Some(t), Some(expected)) = (&f.result, hint) {
                pairs.push((&t.name.0, expected));
            }
            self.infer(base, &f.generics, &pairs, n.1)?
        } else {
            apply(
                base,
                &explicit
                    .iter()
                    .map(|a| substitute(a, types))
                    .collect::<Vec<_>>(),
            )
        };
        if self.instances.insert(key.clone()) {
            if self.instances.len() > 1024 {
                return Err((n.1, "generic function expansion limit exceeded".into()));
            }
            let bindings = self.bindings(&f.generics, &parts(&key).1, n.1)?;
            let mut instance = f.clone();
            instance.name.0 = key.clone();
            self.enqueue(instance, bindings)?;
        }
        n.0 = key;
        Ok(self
            .out
            .functions
            .iter()
            .find(|f| f.name.0 == n.0)
            .and_then(|f| f.result.as_ref())
            .map(|t| t.name.0.clone()))
    }

    fn variant(
        &mut self,
        n: &mut Name,
        actual: &[Option<String>],
        hint: Option<&str>,
    ) -> Result<Option<String>> {
        let mut matches = self
            .source
            .records
            .iter()
            .filter_map(|r| r.variants.iter().find(|v| v.name.0 == n.0).map(|v| (r, v)));
        let Some((r, v)) = matches.next() else {
            return Ok(None);
        };
        if matches.next().is_some() {
            return Err((
                n.1,
                "ambiguous variant, qualify it with the enum name".into(),
            ));
        }
        let owner = if let Some(h) = hint.filter(|h| parts(h).0 == r.name.0) {
            h.into()
        } else {
            let pairs = r.fields[v.fields.clone()]
                .iter()
                .zip(actual)
                .filter_map(|(f, a)| Some((f.annotation.name.0.as_str(), a.as_deref()?)))
                .collect::<Vec<_>>();
            self.infer(&r.name.0, &r.generics, &pairs, n.1)?
        };
        self.ensure(&owner, n.1)?;
        n.0 = format!("{owner}.{}", n.0);
        Ok(Some(owner))
    }

    fn expr(
        &mut self,
        e: &mut Expr,
        locals: &Types,
        types: &Types,
        hint: Option<&str>,
    ) -> Result<Option<String>> {
        Ok(Some(match e {
            Expr::Local(n)
                if self.place(&n.0, locals).is_none()
                    && !locals.contains_key(n.0.split('.').next().unwrap()) =>
            {
                return self.call(n, &mut [], locals, types, hint);
            }
            Expr::Local(n) | Expr::Move(n) | Expr::Clone(n) | Expr::Borrow(n, _) => {
                return Ok(self.place(&n.0, locals));
            }
            Expr::Boolean(_) => "boolean".into(),
            Expr::Number(_) => "int".into(),
            Expr::Decimal(_) => "f64".into(),
            Expr::String(_) => "string".into(),
            Expr::Char(_) => "char".into(),
            Expr::Cast(a, t) => {
                self.expr(a, locals, types, None)?;
                t.0 = substitute(&t.0, types);
                t.0.clone()
            }
            Expr::Unary(_, a) => return self.expr(a, locals, types, hint),
            Expr::Binary(op, a, b) => {
                let left = self.expr(a, locals, types, None)?;
                let right = self.expr(b, locals, types, None)?;
                if op.comparison() {
                    "boolean".into()
                } else if matches!(**a, Expr::Number(_) | Expr::Decimal(_)) {
                    return Ok(right.or(left));
                } else {
                    return Ok(left.or(right));
                }
            }
            Expr::Call(n, args) => return self.call(n, args, locals, types, hint),
            Expr::Record(n, fields) => {
                n.0 = substitute(&n.0, types);
                let mut actual = vec![];
                for (field, value) in fields {
                    if let Some(ty) = self.expr(value, locals, types, None)? {
                        actual.push((&field.0, ty))
                    }
                }
                if let Some(r) = self.source.records.iter().find(|r| r.name.0 == n.0)
                    && !r.generics.is_empty()
                {
                    if let Some(h) = hint.filter(|h| parts(h).0 == n.0) {
                        n.0 = h.into()
                    } else {
                        let pairs = actual
                            .iter()
                            .filter_map(|(name, ty)| {
                                Some((
                                    r.fields
                                        .iter()
                                        .find(|f| &f.name.0 == *name)?
                                        .annotation
                                        .name
                                        .0
                                        .as_str(),
                                    ty.as_str(),
                                ))
                            })
                            .collect::<Vec<_>>();
                        n.0 = self.infer(&n.0, &r.generics, &pairs, n.1)?;
                    }
                }
                self.ensure(&n.0, n.1)?;
                n.0.clone()
            }
        }))
    }

    fn block(
        &mut self,
        body: &mut [Statement],
        mut locals: Types,
        types: &Types,
        result: Option<&str>,
    ) -> Result<()> {
        use Statement::*;
        for statement in body {
            match statement {
                Bind(_, name, annotation, init) => {
                    if let Some(t) = annotation {
                        t.name.0 = substitute(&t.name.0, types);
                        self.ensure(&t.name.0, t.name.1)?;
                    }
                    let hint = annotation.as_ref().map(|t| t.name.0.as_str());
                    let actual = init
                        .as_mut()
                        .map(|e| self.expr(e, &locals, types, hint))
                        .transpose()?
                        .flatten();
                    if let Some(ty) = hint.map(str::to_owned).or(actual) {
                        locals.insert(name.0.clone(), ty);
                    }
                }
                Call(n, args) => {
                    self.call(n, args, &locals, types, None)?;
                }
                Return(_, Some(e)) => {
                    self.expr(e, &locals, types, result)?;
                }
                Assign(n, _, e) => {
                    self.expr(e, &locals, types, self.place(&n.0, &locals).as_deref())?;
                }
                Print(_, e) => {
                    self.expr(e, &locals, types, None)?;
                }
                If(e, a, b) => {
                    self.expr(e, &locals, types, None)?;
                    self.block(a, locals.clone(), types, result)?;
                    self.block(b, locals.clone(), types, result)?;
                }
                While(e, b) => {
                    if let Some(e) = e {
                        self.expr(e, &locals, types, None)?;
                    }
                    self.block(b, locals.clone(), types, result)?;
                }
                For(n, a, b, _, body) => {
                    self.expr(a, &locals, types, None)?;
                    self.expr(b, &locals, types, None)?;
                    let mut inner = locals.clone();
                    inner.insert(n.0.clone(), "int".into());
                    self.block(body, inner, types, result)?;
                }
                Block(b) => self.block(b, locals.clone(), types, result)?,
                Proof(_, conditions, b) => {
                    let mut proof_locals = locals.clone();
                    if let Some(ty) = result {
                        proof_locals.insert("result".into(), ty.into());
                    }
                    for (e, _) in conditions {
                        self.expr(e, &proof_locals, types, None)?;
                    }
                    self.block(b, locals.clone(), types, result)?;
                }
                Match(_, e, arms) => {
                    let ty = self.expr(e, &locals, types, None)?;
                    for arm in arms {
                        let mut inner = locals.clone();
                        if let Some(r) = self
                            .out
                            .records
                            .iter()
                            .find(|r| Some(&r.name.0) == ty.as_ref())
                        {
                            if let Some((prefix, variant)) = arm.variant.0.split_once('.') {
                                let prefix = substitute(prefix, types);
                                if prefix == parts(&r.name.0).0 || prefix == r.name.0 {
                                    arm.variant.0 = format!("{}.{variant}", r.name.0)
                                }
                            }
                            if let Some(v) = r.variants.iter().find(|v| {
                                Some(v.name.0.as_str()) == arm.variant.0.rsplit('.').next()
                            }) {
                                for (n, field) in
                                    arm.bindings.iter().zip(&r.fields[v.fields.clone()])
                                {
                                    inner.insert(n.0.clone(), field.annotation.name.0.clone());
                                }
                            }
                        }
                        self.block(&mut arm.body, inner, types, result)?;
                    }
                }
                Jump(..) | Return(_, None) => {}
            }
        }
        Ok(())
    }
}
