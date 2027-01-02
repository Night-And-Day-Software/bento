//! Specialize source declarations before computing layouts. All concrete bodies
//! still pass through ordinary HIR checking and the MIR ownership verifier.
mod callables;
use super::*;
use syntax::{Program, TypeParam};

pub(super) fn is_callable(name: &str) -> bool {
    name.starts_with("$fn<") || name.starts_with("$fn_mut<")
}

type Types = HashMap<String, String>;

pub(super) fn parts(name: &str) -> (&str, Vec<&str>) {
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
    if matches!(base, "$fn" | "$fn_mut") {
        for (i, arg) in args.iter().enumerate() {
            if i + 1 != args.len() || *arg != "void" {
                check_type(p, arg, span, params, has_self)?;
            }
        }
        return Ok(());
    }
    let count = if base == "$tuple" {
        args.len()
    } else if base.starts_with("$array") {
        1
    } else if Ty::parse(base).is_some()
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
            if let Some((_, members)) = r.trait_blocks.iter().find(|(s, _)| s == span) {
                for (method, at) in members {
                    if !tr.methods.iter().any(|m| &m.name.0 == method) {
                        return Err((
                            *at,
                            format!("method '{method}' is not a member of trait {name}"),
                        ));
                    }
                }
                for m in &tr.methods {
                    if !members.iter().any(|n| n.0 == m.name.0) {
                        return Err((
                            *span,
                            format!("missing method '{}' required by {name}", m.name.0),
                        ));
                    }
                }
            }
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
    dispatch: HashMap<String, (usize, Vec<String>)>,
    pending: Vec<Types>,
    instances: HashSet<String>,
    return_type: Option<String>,
}

pub(super) fn expand(p: &Program) -> Result<Program> {
    validate(p)?;
    let mut cx = Expansion {
        source: p,
        out: Program {
            io: p.io,
            traits: vec![],
            records: vec![],
            functions: vec![],
        },
        dispatch: HashMap::new(),
        pending: vec![],
        instances: HashSet::new(),
        return_type: None,
    };
    for f in &p.functions {
        if f.owner.is_none() && f.generics.is_empty() {
            cx.enqueue(f.clone(), Types::new())?;
        }
    }
    for r in &p.records {
        if r.generics.is_empty() {
            cx.ensure(&r.name.0, r.name.1)?;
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
        cx.return_type = result.clone();
        cx.block(&mut body, locals, &types, result.as_deref())?;
        cx.out.functions[i].body = body;
        i += 1;
    }
    cx.finish_dispatch();
    Ok(cx.out)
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
        if matches!(base, "$fn" | "$fn_mut") {
            return self.declare_callable(name, span);
        }
        if base == "$tuple" || base.starts_with("$array") {
            let tuple = base == "$tuple";
            let len = if tuple {
                args.len()
            } else {
                base["$array".len()..]
                    .parse::<usize>()
                    .unwrap_or(usize::MAX)
            };
            if !(1..=1024).contains(&len) {
                return Err((span, "aggregate length must be between 1 and 1024".into()));
            }
            for arg in &args {
                self.ensure(arg, span)?;
            }
            let fields = (0..len)
                .map(|i| syntax::Field {
                    name: (
                        if tuple {
                            i.to_string()
                        } else {
                            format!("${i}")
                        },
                        span,
                    ),
                    annotation: Annotation {
                        name: (args[if tuple { i } else { 0 }].into(), span),
                        mode: Mode::Owned,
                        lifetime: None,
                        args: vec![],
                    },
                    public: true,
                    default: None,
                })
                .collect();
            self.out.records.push(syntax::Record {
                name: (name.into(), span),
                fields,
                generics: vec![],
                trait_blocks: vec![],
                implements: vec![],
                variants: vec![],
                class: false,
                lifetimes: vec![],
                move_only: false,
                destructor: None,
            });
            return Ok(());
        }
        let Some(template) = self.source.records.iter().find(|r| r.name.0 == base) else {
            return Err((span, format!("unknown type '{name}'")));
        };
        let mut types = self.bindings(&template.generics, &args, span)?;
        // A type argument can instantiate this same record through a method signature.
        if self.out.records.iter().any(|r| r.name.0 == name) {
            return Ok(());
        }
        types.insert("Self".into(), name.into());
        let mut r = template.clone();
        r.name.0 = name.into();
        if template
            .fields
            .first()
            .is_some_and(|f| f.annotation.name.0 == "$heap")
        {
            r.name.1 = span;
        }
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
        self.project(locals.get(path.next()?)?.clone(), path)
    }

    fn project<'a>(&self, mut ty: String, path: impl Iterator<Item = &'a str>) -> Option<String> {
        for part in path {
            let r = self.out.records.iter().find(|r| r.name.0 == ty)?;
            ty = r
                .fields
                .iter()
                .find(|f| f.name.0 == part || (part == "#" && f.name.0 == "$0"))?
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
                found.remove(&n.0).ok_or_else(|| {
                    (
                        span,
                        format!(
                            "cannot infer type parameter '{}'",
                            n.0.trim_start_matches('$')
                        ),
                    )
                })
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
        if self.place(&n.0, locals).is_some_and(|ty| {
            is_callable(&ty)
                || parts(&ty)
                    .0
                    .rsplit('#')
                    .next()
                    .unwrap()
                    .starts_with("$closure")
        }) {
            n.0.push_str(".call");
        }
        if n.0 == "c_callback" {
            return Ok(Some("usize".into()));
        }
        if matches!(n.0.as_str(), "#load" | "#store" | "ptr_offset") {
            let Some((ptr, rest)) = args.split_first_mut() else {
                return Err((n.1, "expected a pointer".into()));
            };
            let ty = self.expr(ptr, locals, types, None)?;
            for arg in rest {
                self.expr(arg, locals, types, None)?;
            }
            if n.0 == "#load"
                && let Some(Ty::Ptr(p)) = ty.as_deref().and_then(Ty::parse)
            {
                return Ok(Some(p.element.name().into()));
            }
            return Ok(ty);
        }
        if matches!(n.0.as_str(), "#render" | "#interpolate") {
            for arg in args {
                self.expr(arg, locals, types, None)?;
            }
            return Ok(Some("string".into()));
        }
        if n.0 == "none" || n.0 == "Option.none" {
            n.0 = "Option.None".into();
        }
        // Supply the missing type of a unit variant or the opposite Result
        // payload from the expected enum or a concrete function parameter.
        let (base, explicit) = parts(&n.0);
        let mut hints = vec![];
        if let Some(f) = self.source.functions.iter().find(|f| f.name.0 == base)
            && f.generics.len() == explicit.len()
        {
            let map = f
                .generics
                .iter()
                .zip(explicit)
                .map(|((n, _), arg)| (n.0.clone(), substitute(arg, types)))
                .collect();
            hints = f
                .params
                .iter()
                .map(|(_, t)| substitute(&t.name.0, &map))
                .collect();
        } else if let Some((receiver, method)) = n.0.rsplit_once('.')
            && let Some(owner) = self.place(receiver, locals)
            && let Some(f) = self
                .out
                .functions
                .iter()
                .find(|f| f.name.0 == format!("{owner}.{method}"))
        {
            hints = f
                .params
                .iter()
                .skip(1)
                .map(|(_, t)| t.name.0.clone())
                .collect();
        } else if let Some(owner) =
            n.0.split_once('.')
                .map(|(p, _)| substitute(p, types))
                .filter(|p| p.contains('<'))
                .or_else(|| hint.map(str::to_owned))
        {
            let (kind, params) = parts(&owner);
            match (kind, n.0.rsplit('.').next(), params.as_slice()) {
                ("Box", Some("new"), [t])
                | ("Option", Some("Some"), [t])
                | ("Result", Some("Ok"), [t, _])
                | ("Result", Some("Err"), [_, t]) => hints.push((*t).to_owned()),
                _ => {}
            }
        }
        let actual = args
            .iter_mut()
            .enumerate()
            .map(|(i, a)| self.expr(a, locals, types, hints.get(i).map(String::as_str)))
            .collect::<Result<Vec<_>>>()?;
        // Keep the full array type (including its length) in the borrow,
        // and specialize the element type separately for get/set and Option.
        if let Some(method @ ("view" | "view_mut" | "iter" | "iter_mut")) =
            n.0.strip_prefix("#slice#")
            && let Some(Some(array)) = actual.first()
            && array.starts_with("$array")
        {
            let element = parts(array).1[0];
            n.0 = format!("#slice#array_{method}<{array},{element}>");
        }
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
        let candidates = self
            .source
            .records
            .iter()
            .filter(|r| !r.name.0.starts_with('#'))
            .filter_map(|r| r.variants.iter().find(|v| v.name.0 == n.0).map(|v| (r, v)))
            .collect::<Vec<_>>();
        let expected = hint.map(|h| parts(h).0);
        let preferred = candidates
            .iter()
            .any(|(r, _)| Some(r.name.0.as_str()) == expected);
        let user_defined = candidates
            .iter()
            .any(|(r, _)| !matches!(r.name.0.as_str(), "Option" | "Result"));
        let mut matches = candidates.into_iter().filter(|(r, _)| {
            if preferred {
                Some(r.name.0.as_str()) == expected
            } else {
                !user_defined || !matches!(r.name.0.as_str(), "Option" | "Result")
            }
        });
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

    // A final subscript on a list lowers to its checked accessor. Leave
    // fixed arrays and paths with other dynamic projections to MIR lowering.
    fn list_index(&self, n: &Name, indices: &[Expr], locals: &Types) -> Option<(String, Expr)> {
        let (base, field) = n.0.rsplit_once('.')?;
        let index = match (field, indices) {
            ("#", [index]) => index.clone(),
            (_, []) => Expr::Number(field.strip_prefix('$')?.parse().ok()?),
            _ => return None,
        };
        let ty = self.place(base, locals)?;
        if !ty.starts_with("List<")
            || !self.out.records.iter().any(|r| {
                r.name.0 == ty
                    && r.fields
                        .first()
                        .is_some_and(|f| f.annotation.name.0 == "$heap")
            })
        {
            return None;
        }
        Some((base.into(), index))
    }

    fn expr(
        &mut self,
        e: &mut Expr,
        locals: &Types,
        types: &Types,
        hint: Option<&str>,
    ) -> Result<Option<String>> {
        if let Expr::Local(n) = e
            && !locals.contains_key(n.0.split('.').next().unwrap())
            && self.source.functions.iter().any(|f| {
                f.name.0 == n.0 && f.owner.is_none() && f.generics.is_empty() && f.test.is_none()
            })
        {
            let target = n.clone();
            return self.wrap(e, target, false, hint).map(Some);
        }
        let actual = self.expr_inner(e, locals, types, hint)?;
        if hint.is_some_and(is_callable)
            && let Some(ty) = &actual
            && parts(ty)
                .0
                .rsplit('#')
                .next()
                .unwrap()
                .starts_with("$closure")
        {
            let span = match e {
                Expr::Local(n) | Expr::Move(n) | Expr::Clone(n) | Expr::Record(n, _) => n.1,
                _ => return Ok(actual),
            };
            return self
                .wrap(e, (format!("{ty}.call"), span), true, hint)
                .map(Some);
        }
        Ok(actual)
    }

    fn expr_inner(
        &mut self,
        e: &mut Expr,
        locals: &Types,
        types: &Types,
        hint: Option<&str>,
    ) -> Result<Option<String>> {
        if let Expr::Call(n, args) = e
            && matches!(n.0.as_str(), "#format" | "#to_string")
        {
            *e = super::format::expand(n, args)?;
        }
        // Only the bundled slice module can name this intrinsic. Its argument
        // is a parameter whose fixed length is known after specialization.
        if let Expr::Call((name, span), args) = e
            && name == "#array_len"
        {
            let len = match args.as_slice() {
                [Expr::Local(n)] => self
                    .place(&n.0, locals)
                    .and_then(|ty| parts(&ty).0.strip_prefix("$array")?.parse().ok()),
                _ => None,
            }
            .ok_or((*span, "expected a fixed array".to_owned()))?;
            *e = Expr::Number(len);
        }
        let (place, indices) = match &*e {
            Expr::Indexed(place, indices) => (&**place, indices.as_slice()),
            other => (other, &[][..]),
        };
        if let Expr::Local(n) | Expr::Clone(n) | Expr::Borrow(n, _) = place
            && let Some((base, index)) = self.list_index(n, indices, locals)
        {
            let method = match place {
                Expr::Borrow(_, Mode::Shared) => "borrow",
                Expr::Borrow(_, Mode::Exclusive) => "borrow_mut",
                _ => "get",
            };
            *e = Expr::Call((format!("{base}.{method}"), n.1), vec![index]);
        }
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
            Expr::Project(base, path, indices) => {
                let ty = self.expr(base, locals, types, None)?;
                for index in indices {
                    self.expr(index, locals, types, None)?;
                }
                return Ok(ty.and_then(|ty| self.project(ty, path.0.split('.').skip(1))));
            }
            Expr::Indexed(place, indices) => {
                for index in indices {
                    self.expr(index, locals, types, None)?;
                }
                return self.expr(place, locals, types, hint);
            }
            Expr::Try(inner, span) => {
                // Constructors immediately under ? have an expected error
                // type from the enclosing function, even in a local binding.
                if hint.is_none()
                    && let Expr::Call((name, site), args) = &mut **inner
                    && matches!(name.as_str(), "Ok" | "Result.Ok")
                    && let [arg] = args.as_mut_slice()
                    && let Some(("Result", outer)) = self.return_type.as_deref().map(parts)
                {
                    let error = outer[1].to_owned();
                    let payload = self
                        .expr(arg, locals, types, None)?
                        .ok_or_else(|| (*span, "cannot infer Ok payload".into()))?;
                    let ty = format!("Result<{payload},{error}>");
                    self.ensure(&ty, *site)?;
                    *name = format!("{ty}.Ok");
                    return Ok(Some(payload));
                }
                let outer = self.return_type.as_deref().map(parts);
                let expected = match (&**inner, outer) {
                    (Expr::Call((n, _), _), Some(("Result", args)))
                        if matches!(n.as_str(), "Ok" | "Err" | "Result.Ok" | "Result.Err") =>
                    {
                        Some(format!("Result<{},{}>", hint.unwrap_or(args[0]), args[1]))
                    }
                    (Expr::Local((n, _)), Some(("Option", args)))
                        if matches!(
                            n.as_str(),
                            "none" | "None" | "Option.None" | "Option.none"
                        ) =>
                    {
                        Some(format!("Option<{}>", hint.unwrap_or(args[0])))
                    }
                    _ => None,
                };
                let actual = self
                    .expr(inner, locals, types, expected.as_deref())?
                    .ok_or_else(|| (*span, "? expects Option or Result".into()))?;
                match parts(&actual) {
                    ("Option" | "Result", args) if !args.is_empty() => args[0].to_owned(),
                    _ => return Err((*span, "? expects Option or Result".into())),
                }
            }
            Expr::Boolean(_) => "boolean".into(),
            Expr::Number(_) => "int".into(),
            Expr::Decimal(_) => "f64".into(),
            Expr::CString(_) => "cstr".into(),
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
            Expr::Record(n, fields)
                if n.0.starts_with("$array")
                    && hint.is_some_and(|h| h.starts_with("List<"))
                    && self
                        .source
                        .records
                        .iter()
                        .any(|r| r.name.0 == "List" && r.name.1.start == r.name.1.end) =>
            {
                let owner = hint.unwrap();
                let item = parts(owner).1[0];
                self.ensure(owner, n.1)?;
                let key = format!("{owner}.$literal{}", fields.len());
                // Reuse normal argument evaluation, including moves and ? cleanup.
                if !self.out.functions.iter().any(|f| f.name.0 == key) {
                    let mut f = self
                        .out
                        .functions
                        .iter()
                        .find(|f| f.name.0 == format!("{owner}.new"))
                        .unwrap()
                        .clone();
                    f.name.0 = key.clone();
                    f.params = (0..fields.len())
                        .map(|i| {
                            (
                                (format!("$arg{i}"), n.1),
                                Annotation {
                                    name: (item.into(), n.1),
                                    mode: Mode::Owned,
                                    lifetime: None,
                                    args: vec![],
                                },
                            )
                        })
                        .collect();
                    self.enqueue(f, Types::new())?;
                }
                let mut args = vec![];
                for (_, mut value) in std::mem::take(fields) {
                    self.expr(&mut value, locals, types, Some(item))?;
                    args.push(value);
                }
                *e = Expr::Call((key, n.1), args);
                owner.into()
            }
            Expr::Record(n, fields) if n.0 == "$tuple" || n.0.starts_with("$array") => {
                let tuple = n.0 == "$tuple";
                let expected = hint.map(parts).filter(|(base, _)| *base == n.0);
                if let Some((base, args)) = hint.map(parts) {
                    if tuple && base == "$tuple" && args.len() != fields.len() {
                        return Err((
                            n.1,
                            format!(
                                "expected {} tuple elements, found {}",
                                args.len(),
                                fields.len()
                            ),
                        ));
                    }
                    if !tuple && base.starts_with("$array") && base != n.0 {
                        return Err((
                            n.1,
                            format!(
                                "expected array length {}, found {}",
                                &base["$array".len()..],
                                fields.len()
                            ),
                        ));
                    }
                }
                if fields.is_empty() {
                    return Err((n.1, "empty arrays are unsupported".into()));
                }
                let mut args = Vec::new();
                for (i, (_, value)) in fields.iter_mut().enumerate() {
                    let target = expected
                        .as_ref()
                        .and_then(|(_, args)| args.get(if tuple { i } else { 0 }))
                        .copied()
                        .or_else(|| {
                            if tuple {
                                None
                            } else {
                                args.first().map(String::as_str)
                            }
                        });
                    let actual = self.expr(value, locals, types, target)?;
                    if tuple || i == 0 {
                        args.push(
                            target
                                .map(str::to_owned)
                                .or(actual)
                                .ok_or_else(|| (n.1, "cannot infer element type".to_owned()))?,
                        );
                    }
                }
                n.0 = apply(&n.0, &args);
                self.ensure(&n.0, n.1)?;
                n.0.clone()
            }
            Expr::Record(n, fields) => {
                n.0 = substitute(&n.0, types);
                let mut actual = vec![];
                let concrete = hint.filter(|h| parts(h).0 == n.0).unwrap_or(&n.0);
                if concrete.contains('<') {
                    self.ensure(concrete, n.1)?;
                }
                for (field, value) in fields {
                    let expected = self
                        .out
                        .records
                        .iter()
                        .find(|r| r.name.0 == concrete)
                        .and_then(|r| r.fields.iter().find(|f| f.name.0 == field.0))
                        .map(|f| f.annotation.name.0.clone());
                    if let Some(ty) = self.expr(value, locals, types, expected.as_deref())? {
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
            // The parser marks iterator loops so explicit next() calls and
            // user-written matches keep their ordinary meaning.
            if let While(condition, body) = statement
                && let [Match(span, Expr::Call(name, _), arms)] = body.as_mut_slice()
                && let Some(cursor) = name.0.strip_suffix(".$next")
            {
                if locals.get(cursor).is_some_and(|ty| {
                    matches!(parts(ty).0, "#slice#IterMut" | "#slice#ArrayIterMut")
                }) {
                    // Reborrow only after advancing. Continue advances once,
                    // and break leaves a named cursor on its current element.
                    let current = Expr::Call((format!("{cursor}.current"), *span), vec![]);
                    *condition = Some(Expr::Call((format!("{cursor}.advance"), *span), vec![]));
                    let arm = &mut arms[0];
                    let mut loop_body = std::mem::take(&mut arm.body);
                    loop_body.insert(0, Bind(false, arm.bindings[0].clone(), None, Some(current)));
                    *body = loop_body;
                } else {
                    name.0 = format!("{cursor}.next");
                }
            }
            if let Call(n, args) = statement
                && matches!(n.0.as_str(), "#format" | "#to_string")
            {
                // Keep side effects and release a discarded formatting result.
                let value = super::format::expand(n, args)?;
                *statement = Block(vec![Bind(
                    false,
                    ("$discard_format".into(), n.1),
                    None,
                    Some(value),
                )]);
            }
            let assignment = match &*statement {
                Assign(n, None, value) => Some((n, &[][..], value)),
                IndexedAssign(n, indices, None, value) => Some((n, indices.as_slice(), value)),
                _ => None,
            };
            if let Some((n, indices, value)) = assignment
                && let Some((base, index)) = self.list_index(n, indices, &locals)
            {
                *statement = Call((format!("{base}.set"), n.1), vec![index, value.clone()]);
            }
            match statement {
                Closure(..) => unreachable!("closures expanded during parsing"),
                Bind(mutable, name, annotation, init) => {
                    if let Some(t) = annotation {
                        t.name.0 = substitute(&t.name.0, types);
                        // Check borrowed literals without erasing their record
                        // and its loans into the owned dispatch enum.
                        if t.mode == Mode::Owned
                            && is_callable(&t.name.0)
                            && let Some(e) = init
                            && matches!(&*e, Expr::Record((owner, _), fields)
                                if owner.rsplit('#').next().unwrap().starts_with("$closure")
                                && fields.iter().any(|(_, v)| matches!(v, Expr::Borrow(..))))
                        {
                            if !*mutable && t.name.0.starts_with("$fn_mut<") {
                                return Err((
                                    t.name.1,
                                    "borrowed fn mut requires a var closure".into(),
                                ));
                            }
                            let ty = self.expr(e, &locals, types, None)?.expect("record type");
                            self.check_callable(
                                &format!("{ty}.call"),
                                name.1,
                                true,
                                Some(&t.name.0),
                            )?;
                            *annotation = None;
                            locals.insert(name.0.clone(), ty);
                            continue;
                        }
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
                IndexedCall(e) => {
                    self.expr(e, &locals, types, None)?;
                }
                IndexedAssign(n, indices, _, e) => {
                    for index in indices {
                        self.expr(index, &locals, types, None)?;
                    }
                    self.expr(e, &locals, types, self.place(&n.0, &locals).as_deref())?;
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
                Unsafe(b) | Block(b) => self.block(b, locals.clone(), types, result)?,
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
                            if parts(&r.name.0).0 == "Option"
                                && matches!(arm.variant.0.as_str(), "none" | "Option.none")
                            {
                                arm.variant.0 = "None".into();
                            }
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
