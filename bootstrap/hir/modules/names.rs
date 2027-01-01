//! Resolve each file against only its own declarations and explicit imports.
//! '#' cannot occur in a Parcel identifier. Dots remain available for fields,
//! variants and methods after replacing a module path with a unique name.
use super::*;
use syntax::{Function, TypeParam};

#[derive(Clone, Default)]
pub(super) struct Exports {
    public: HashMap<String, Vec<String>>,
    private: HashSet<String>,
}

impl Exports {
    pub fn intrinsics(names: &[&str]) -> Self {
        let mut exports = Self::default();
        for &name in names {
            exports.public.insert(name.into(), vec![format!("#{name}")]);
        }
        exports
    }
    pub fn child(&mut self, stem: &str, file: Self) {
        for (key, values) in file.public {
            self.public.insert(format!("{stem}.{key}"), values.clone());
            self.public.entry(key).or_default().extend(values);
        }
        for key in file.private {
            self.private.insert(format!("{stem}.{key}"));
            self.private.insert(key);
        }
    }
    fn get(&self, key: &str, s: Span) -> Result<String> {
        match self.public.get(key).map(Vec::as_slice) {
            Some([one]) => Ok(one.clone()),
            Some(_) => Err((
                s,
                format!("ambiguous export '{key}', qualify it by file name"),
            )),
            None if self.private.contains(key) => Err((
                s,
                format!("private declaration '{key}', use declare pub to export it"),
            )),
            None => Err((s, format!("module does not export '{key}'"))),
        }
    }
}

#[derive(Default)]
pub(super) struct Namespace {
    symbols: HashMap<String, String>,
    modules: HashMap<String, Exports>,
    exports: Exports,
    variants: HashMap<String, Vec<String>>,
    locals: HashSet<String>,
}

impl Namespace {
    pub fn new(id: usize, p: &Program, public: &[Name], slice: bool) -> Result<Self> {
        let mut ns = Self::default();
        let names = p
            .functions
            .iter()
            .filter(|f| f.owner.is_none())
            .map(|f| &f.name)
            .chain(p.records.iter().map(|r| &r.name))
            .chain(p.traits.iter().map(|t| &t.name));
        for (name, s) in names {
            if s.start == s.end {
                continue;
            }
            if matches!(
                name.as_str(),
                "Option" | "Result" | "Self" | "void" | "never" | "i64" | "number" | "panic"
            ) || Ty::parse(name).is_some()
            {
                return Err((*s, format!("reserved declaration name '{name}'")));
            }
            let internal = if slice {
                format!("#slice#{name}")
            } else if id == 0 && name == "main" {
                name.clone()
            } else {
                format!("#{id}#{name}")
            };
            if ns.symbols.insert(name.clone(), internal.clone()).is_some() {
                return Err((*s, format!("duplicate declaration '{name}'")));
            }
            if public.iter().any(|n| n.0 == *name) {
                ns.exports.public.insert(name.clone(), vec![internal]);
            } else {
                ns.exports.private.insert(name.clone());
            }
        }
        for r in &p.records {
            if let Some(key) = ns.symbols.get(&r.name.0) {
                for v in &r.variants {
                    ns.variants
                        .entry(v.name.0.clone())
                        .or_default()
                        .push(format!("{key}.{}", v.name.0));
                }
            }
        }
        if slice {
            ns.symbols.insert("array_len".into(), "#array_len".into());
        }
        Ok(ns)
    }
    // Only trusted bundled modules may borrow raw bytes or adopt validated UTF-8.
    pub fn native_string_intrinsics(&mut self) {
        self.string_intrinsics();
        for name in ["string_data", "take_utf8"] {
            self.symbols.insert(name.into(), format!("#{name}"));
        }
    }
    pub fn collection_intrinsics(&mut self) {
        self.symbols.insert("key_hash".into(), "#key_hash".into());
    }
    pub fn string_intrinsics(&mut self) {
        self.symbols
            .insert("byte_count".into(), "#byte_count".into());
        self.symbols
            .insert("join_strings".into(), "#join_strings".into());
    }
    fn available(&self, key: &str, s: Span) -> Result<()> {
        if self.symbols.contains_key(key) || self.modules.contains_key(key) {
            return Err((s, format!("duplicate import or declaration '{key}'")));
        }
        Ok(())
    }
    pub fn import(&mut self, default: String, items: Exports, i: &Import) -> Result<()> {
        if i.members.is_empty() {
            let (key, s) = i.alias.clone().unwrap_or((default, i.span));
            if key.is_empty()
                || !key.chars().enumerate().all(|(j, c)| {
                    c == '_' || c.is_ascii_alphabetic() || j > 0 && c.is_ascii_digit()
                })
            {
                return Err((s, "use 'as' to give this path a valid module name".into()));
            }
            self.available(&key, s)?;
            self.modules.insert(key, items);
        } else {
            for (item, alias) in &i.members {
                let (key, s) = alias.as_ref().unwrap_or(item);
                self.available(key, *s)?;
                self.symbols
                    .insert(key.clone(), items.get(&item.0, item.1)?);
            }
        }
        Ok(())
    }

    // Native modules have no source location. Retain their visible names
    // for editor queries, including selective imports and aliases.
    pub fn builtins(&self) -> Vec<(String, String)> {
        let mut result = vec![];
        let mut add = |path: String, key: &str| {
            if matches!(
                key,
                "#format" | "#to_string" | "#println" | "#prevent" | "#assert"
            ) {
                result.push((path, key[1..].to_owned()));
            }
        };
        for (alias, key) in &self.symbols {
            add(alias.clone(), key);
        }
        for (alias, module) in &self.modules {
            for (member, keys) in &module.public {
                if let [key] = keys.as_slice() {
                    add(format!("{alias}.{member}"), key);
                }
            }
        }
        result.sort();
        result
    }

    pub fn imported(&self, dependencies: &Program) -> Vec<Name> {
        let declarations = dependencies
            .functions
            .iter()
            .map(|f| &f.name)
            .chain(dependencies.traits.iter().map(|t| &t.name))
            .chain(dependencies.records.iter().map(|r| &r.name))
            .map(|(name, s)| (name, *s))
            .collect::<HashMap<_, _>>();
        let mut result = vec![];
        for (alias, key) in &self.symbols {
            if let Some(span) = declarations.get(key) {
                result.push((alias.clone(), *span));
            }
        }
        for (alias, module) in &self.modules {
            for (member, keys) in &module.public {
                if let [key] = keys.as_slice()
                    && let Some(span) = declarations.get(key)
                {
                    result.push((format!("{alias}.{member}"), *span));
                }
            }
        }
        result.sort_by(|a, b| a.0.cmp(&b.0));
        result
    }
    fn path(&self, path: &str, s: Span, value: bool) -> Result<String> {
        let (head, tail) = path.split_once('.').unwrap_or((path, ""));
        if (!value && path == "string") || value && self.locals.contains(head) {
            return Ok(path.into());
        }
        if head == "main" && !self.symbols.contains_key(head) {
            return Err((s, "unknown function 'main'".into()));
        }
        if let Some(module) = self.modules.get(head) {
            if tail.is_empty() {
                return Err((s, format!("expected a member of module '{head}'")));
            }
            let (first, rest) = tail.split_once('.').unwrap_or((tail, ""));
            if !rest.is_empty()
                && (module.public.contains_key(tail) || module.private.contains(tail))
            {
                return module.get(tail, s);
            }
            if let Some((second, more)) = rest.split_once('.') {
                let key = format!("{first}.{second}");
                if module.public.contains_key(&key) || module.private.contains(&key) {
                    return Ok(format!("{}.{more}", module.get(&key, s)?));
                }
            }
            let item = module.get(first, s)?;
            return Ok(format!("{item}{}", &tail[first.len()..]));
        }
        if let Some(key) = self.symbols.get(head) {
            return Ok(format!("{key}{}", &path[head.len()..]));
        }
        if value
            && tail.is_empty()
            && let Some(variants) = self.variants.get(head)
        {
            if let [key] = variants.as_slice() {
                return Ok(key.clone());
            }
            return Err((s, "ambiguous variant, qualify it with the enum name".into()));
        }
        Ok(path.into())
    }

    fn name(&self, n: &mut Name, value: bool) -> Result<()> {
        // Type applications are stored in the AST in canonical spelling.
        let mut output = String::new();
        let mut start = 0;
        for (end, ch) in
            n.0.char_indices()
                .filter(|(_, c)| matches!(c, '<' | '>' | ','))
        {
            if start < end {
                output.push_str(&self.path(&n.0[start..end], n.1, value && start == 0)?);
            }
            output.push(ch);
            start = end + 1;
        }
        if start < n.0.len() {
            let end = &n.0[start..];
            if end.starts_with('.') {
                output.push_str(end)
            } else {
                output.push_str(&self.path(end, n.1, value && start == 0)?);
            }
        }
        n.0 = output;
        Ok(())
    }
    fn bounds(&self, params: &mut [TypeParam]) -> Result<()> {
        for (_, b) in params {
            if let Some(n) = b {
                self.name(n, false)?;
            }
        }
        Ok(())
    }
    pub(super) fn test_assertions(&mut self, assertions: Exports) -> Result<()> {
        for name in ["assert", "assert_eq", "assert_ne"] {
            if !self.modules.contains_key(name) {
                self.symbols
                    .entry(name.into())
                    .or_insert(assertions.get(name, (0..0).into())?);
            }
        }
        Ok(())
    }
    pub(super) fn function(&mut self, f: &mut Function) -> Result<()> {
        self.locals = f.params.iter().map(|(n, _)| n.0.clone()).collect();
        self.bounds(&mut f.generics)?;
        for t in f.params.iter_mut().map(|(_, t)| t).chain(&mut f.result) {
            self.name(&mut t.name, false)?;
        }
        // A hybrid contract occupies the same leading slot as a runtime proof.
        if let Some(Statement::Proof(_, _, handler)) = f.body.first()
            && let [Statement::Call((name, site), args)] = handler.as_slice()
            && self.path(name, *site, true)? == "#prevent"
        {
            if !args.is_empty() {
                return Err((*site, "compile.prevent expects no arguments".into()));
            }
            compile::prepare(f)?;
        }
        self.block(&mut f.body)
    }
    pub fn resolve(&mut self, p: &mut Program) -> Result<Exports> {
        for r in &mut p.records {
            if r.name.1.start == r.name.1.end {
                continue;
            }
            self.name(&mut r.name, false)?;
            self.bounds(&mut r.generics)?;
            for n in &mut r.implements {
                self.name(n, false)?;
            }
            for field in &mut r.fields {
                self.name(&mut field.annotation.name, false)?;
            }
        }
        for tr in &mut p.traits {
            self.name(&mut tr.name, false)?;
            for m in &mut tr.methods {
                self.function(m)?;
            }
        }
        for f in &mut p.functions {
            if f.name.1.start == f.name.1.end {
                continue;
            }
            self.name(&mut f.name, false)?;
            if let Some(owner) = &mut f.owner {
                *owner = self.symbols[owner].clone();
            }
            self.function(f)?;
        }
        // Every print has already been authorized against its own file.
        p.io = true;
        Ok(std::mem::take(&mut self.exports))
    }
    fn expr(&self, e: &mut Expr) -> Result<()> {
        match e {
            Expr::Project(place, _, indices) | Expr::Indexed(place, indices) => {
                self.expr(place)?;
                for index in indices {
                    self.expr(index)?;
                }
            }
            Expr::Try(a, _) | Expr::Unary(_, a) => self.expr(a)?,
            Expr::Cast(a, n) => {
                self.expr(a)?;
                self.name(n, false)?;
            }
            Expr::Binary(_, a, b) => {
                self.expr(a)?;
                self.expr(b)?;
            }
            Expr::Record(n, fields) => {
                self.name(n, false)?;
                for (_, v) in fields {
                    self.expr(v)?;
                }
            }
            Expr::Call(n, args) => {
                self.name(n, true)?;
                if matches!(n.0.as_str(), "#prevent" | "#assert") {
                    return Err((n.1, "std.compile calls must be statements".into()));
                }
                for a in args {
                    self.expr(a)?;
                }
            }
            Expr::Local(n) => self.name(n, true)?,
            _ => {}
        }
        Ok(())
    }
    fn block(&mut self, body: &mut [Statement]) -> Result<()> {
        use Statement::*;
        let saved = self.locals.clone();
        for stmt in body {
            match stmt {
                Statement::Closure(..) => unreachable!("closures expanded during parsing"),
                Bind(_, n, t, e) => {
                    if let Some(t) = t {
                        self.name(&mut t.name, false)?;
                    }
                    if let Some(e) = e {
                        self.expr(e)?;
                    }
                    self.locals.insert(n.0.clone());
                }
                IndexedAssign(_, indices, _, e) => {
                    for index in indices {
                        self.expr(index)?;
                    }
                    self.expr(e)?;
                }
                IndexedCall(e) | Return(_, Some(e)) | Assign(_, _, e) => self.expr(e)?,
                Print(s, e) => {
                    self.expr(e)?;
                    if !self.modules.contains_key("io") {
                        return Err((*s, "io.println requires @bake(std.io)".into()));
                    }
                    let key = self.path("io.println", *s, true)?;
                    if key != "#println" {
                        *stmt = Call((key, *s), vec![e.clone()]);
                    }
                }
                Call(n, args) => {
                    self.name(n, true)?;
                    if n.0 == "#prevent" {
                        return Err((n.1, "compile.prevent() must be the only statement in the incorrect block of a leading proof".into()));
                    }
                    if n.0 == "#assert" {
                        let [condition, Expr::String(message)] = args.as_slice() else {
                            return Err((
                                n.1,
                                "compile.assert expects a condition and a string literal".into(),
                            ));
                        };
                        compile::require(
                            condition,
                            n.1,
                            &format!("compile.assert failed: {message}"),
                        )?;
                        *stmt = Block(vec![]);
                        continue;
                    }
                    for a in &mut *args {
                        self.expr(a)?;
                    }
                    if n.0 == "#println" {
                        if args.len() != 1 {
                            return Err((n.1, "println expects one argument".into()));
                        }
                        *stmt = Print(n.1, args.pop().unwrap());
                    }
                }
                If(e, a, b) => {
                    self.expr(e)?;
                    self.block(a)?;
                    self.block(b)?;
                }
                While(e, b) => {
                    if let Some(e) = e {
                        self.expr(e)?;
                    }
                    self.block(b)?;
                }
                For(n, a, b, _, body) => {
                    self.expr(a)?;
                    self.expr(b)?;
                    let added = self.locals.insert(n.0.clone());
                    self.block(body)?;
                    if added {
                        self.locals.remove(&n.0);
                    }
                }
                Match(_, e, arms) => {
                    self.expr(e)?;
                    for arm in arms {
                        if arm.variant.0.contains('.') {
                            self.name(&mut arm.variant, false)?;
                        }
                        let outer = self.locals.clone();
                        self.locals.extend(arm.bindings.iter().map(|n| n.0.clone()));
                        self.block(&mut arm.body)?;
                        self.locals = outer;
                    }
                }
                Proof(_, conditions, handler) => {
                    self.locals.insert("result".into());
                    for (e, _) in conditions {
                        self.expr(e)?;
                    }
                    self.locals.remove("result");
                    self.block(handler)?;
                }
                Unsafe(b) | Block(b) => self.block(b)?,
                Jump(..) | Return(_, None) => {}
            }
        }
        self.locals = saved;
        Ok(())
    }
}
