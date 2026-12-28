//! Resolve source places to independent leaf slots. A record operation evaluates
//! all its operands before writing any destination field.
use bento_ast::{
    self as syntax, Annotation, Comparison, Error, Expr, Mode, Name, Span, Statement, Ty,
};
use std::collections::{HashMap, HashSet};

pub struct Function {
    pub main: bool,
    pub params: usize,
    pub result: Option<Ty>,
    pub record: Vec<Ty>,
    pub sources: Vec<Vec<usize>>,
    pub modes: Vec<Mode>,
    pub drops: Vec<Destructor>,
    pub slots: Vec<Slot>,
    pub body: Vec<Action>,
    pub span: Span,
}
#[derive(Clone, Copy, Debug)]
pub struct Destructor {
    pub start: usize,
    pub len: usize,
    pub function: usize,
}
pub struct Slot {
    pub embedded: bool,
    pub rebind: bool,
    pub name: String,
    pub ty: Ty,
    pub mode: Mode,
    pub mutable: bool,
}
pub enum Action {
    Declare(Vec<usize>, bool),
    Set(Vec<usize>, Vec<Value>, Span),
    Replace(
        Vec<usize>,
        Vec<Value>,
        Span,
        Vec<usize>,
        Vec<Destructor>,
        Vec<usize>,
    ),
    ReturnRecord(Vec<Value>),
    Temporary(Vec<usize>, Vec<Value>, Span),
    Pin(Vec<usize>, Vec<Value>, Span),
    PrintReference(Ty, Value),
    Print(Ty, Value),
    Return(Option<Value>, Span),
    Call(usize, Vec<Value>, Option<Ty>, Mode),
    If(Value, Vec<Action>, Vec<Action>),
    Loop(Option<Value>, Vec<Action>, Option<(usize, usize, bool)>),
    Jump(bool, Span),
    Block(Vec<Action>),
}
pub enum Value {
    Boolean(bool),
    Literal(i64),
    String(String),
    Local(usize, Span),
    Clone(usize, Span),
    Move(usize, Span),
    Borrow(usize, Span, Mode),
    Transfer(usize, Span),
    Add(Box<Value>, Box<Value>),
    Compare(Comparison, Box<Value>, Box<Value>),
    Call(usize, Vec<Value>),
    RecordCall(usize, Vec<Value>, usize),
    Record(Vec<(usize, Vec<Value>)>),
}
type Result<T> = std::result::Result<T, Error>;
type Layout = Vec<(String, Ty, Mode, Option<String>)>;
fn instantiate(p: &syntax::Program, t: &Annotation, layout: &Layout) -> Result<Layout> {
    let params = p
        .records
        .iter()
        .find(|r| r.name.0 == t.name.0)
        .map_or(&[][..], |r| r.lifetimes.as_slice());
    if !t.args.is_empty() && params.len() != t.args.len() {
        return Err((t.name.1, "incorrect lifetime argument count".into()));
    }
    Ok(layout
        .iter()
        .map(|(path, ty, m, l)| {
            let life = l
                .as_ref()
                .and_then(|l| params.iter().position(|x| &x.0 == l))
                .and_then(|i| t.args.get(i))
                .map(|x| x.0.clone());
            let mode = match (t.mode, *m) {
                (Mode::Owned, m) => m,
                (_, Mode::Shared) => Mode::Shared,
                (outer, _) => outer,
            };
            (
                path.clone(),
                *ty,
                mode,
                if t.mode == Mode::Owned {
                    life
                } else {
                    t.lifetime.as_ref().map(|x| x.0.clone())
                },
            )
        })
        .collect())
}

struct Context<'a> {
    program: &'a syntax::Program,
    functions: HashMap<String, usize>,
    layouts: HashMap<String, Layout>,
}
impl Context<'_> {
    fn layout(&self, n: &Name) -> Result<&Layout> {
        self.layouts
            .get(&n.0)
            .ok_or_else(|| (n.1, format!("unknown type '{}'", n.0)))
    }
    fn scalar(&self, t: &Annotation) -> Result<Option<Ty>> {
        let fields = self.layout(&t.name)?;
        if !fields[0].0.is_empty() {
            return Ok(None);
        }
        Ok(Some(fields[0].1))
    }
}
fn layout(
    p: &syntax::Program,
    n: &Name,
    layouts: &mut HashMap<String, Layout>,
    stack: &mut HashSet<String>,
) -> Result<Layout> {
    if let Some(l) = layouts.get(&n.0) {
        return Ok(l.clone());
    }
    if !stack.insert(n.0.clone()) {
        return Err((n.1, "recursive value type".into()));
    }
    let r = p
        .records
        .iter()
        .find(|r| r.name.0 == n.0)
        .ok_or_else(|| (n.1, format!("unknown type '{}'", n.0)))?;
    let mut fields = vec![];
    let mut names = HashSet::new();
    for (field, t) in &r.fields {
        if !names.insert(&field.0) {
            return Err((field.1, "duplicate field".into()));
        }
        for (l, s) in t.lifetime.iter().chain(&t.args) {
            if !r.lifetimes.iter().any(|x| x.0 == *l) {
                return Err((*s, format!("undeclared lifetime @{l}")));
            }
        }
        let inner = layout(p, &t.name, layouts, stack)?;
        for (suffix, ty, mode, life) in instantiate(p, t, &inner)? {
            if r.destructor.is_some() && mode != Mode::Owned {
                return Err((field.1, "custom destructors require owned fields".into()));
            }
            fields.push((format!(".{}{suffix}", field.0), ty, mode, life));
        }
    }
    stack.remove(&n.0);
    layouts.insert(n.0.clone(), fields.clone());
    Ok(fields)
}
struct Scope<'a> {
    drops: Vec<Destructor>,
    paths: Vec<String>,
    cx: &'a Context<'a>,
    locals: HashMap<String, usize>,
    types: HashMap<String, (String, Mode)>,
    slots: Vec<Slot>,
    result: Option<Ty>,
    record: Option<String>,
    output: Mode,
    span: Span,
}
fn expect(expected: Ty, actual: Ty, s: Span) -> Result<()> {
    if expected != actual {
        return Err((
            s,
            format!("expected {expected:?}, found {actual:?}").to_lowercase(),
        ));
    }
    Ok(())
}
fn scalar_name(t: Ty) -> String {
    match t {
        Ty::Boolean => "boolean",
        Ty::Int => "int",
        Ty::String => "string",
    }
    .into()
}
impl Scope<'_> {
    fn collect_drops(&mut self, name: &str, base: usize, path: &str) {
        let Some(r) = self.cx.program.records.iter().find(|r| r.name.0 == name) else {
            return;
        };
        if let Some(function) = r.destructor {
            self.paths.push(path.into());
            self.drops.push(Destructor {
                start: base,
                len: self.cx.layouts[name].len(),
                function,
            });
        }
        let mut offset = base;
        for (n, field) in &r.fields {
            self.collect_drops(&field.name.0, offset, &format!("{path}.{}", n.0));
            offset += self.cx.layouts[&field.name.0].len();
        }
    }
    fn bind(&mut self, n: &Name, t: &Name, mode: Mode, mutable: bool) -> Result<Vec<usize>> {
        if self.types.contains_key(&n.0) {
            return Err((n.1, format!("duplicate binding '{}'", n.0)));
        }
        let mut fields = vec![];
        let base = self.slots.len();
        self.collect_drops(&t.0, base, &n.0);
        for (suffix, ty, field_mode, _) in self.cx.layout(t)? {
            let effective = match (mode, *field_mode) {
                (Mode::Owned, m) => m,
                (_, Mode::Shared) => Mode::Shared,
                (outer, _) => outer,
            };
            let name = format!("{}{suffix}", n.0);
            let id = self.slots.len();
            self.locals.insert(name.clone(), id);
            self.slots.push(Slot {
                name,
                ty: *ty,
                mode: effective,
                mutable: if effective == Mode::Owned {
                    mutable
                } else {
                    effective == Mode::Exclusive
                },
                embedded: mode == Mode::Owned && *field_mode != Mode::Owned,
                rebind: mutable,
            });
            fields.push(id);
        }
        self.types.insert(n.0.clone(), (t.0.clone(), mode));
        Ok(fields)
    }
    fn local(&self, n: &Name) -> Result<usize> {
        self.locals
            .get(&n.0)
            .copied()
            .ok_or_else(|| (n.1, format!("unknown binding '{}'", n.0)))
    }
    fn place(&self, n: &Name) -> Result<(String, Mode, bool)> {
        let mut parts = n.0.split('.');
        let (mut ty, mut mode) = self
            .types
            .get(parts.next().unwrap())
            .cloned()
            .ok_or_else(|| (n.1, format!("unknown binding '{}'", n.0)))?;
        let mut through_borrow = false;
        for field in parts {
            through_borrow |= mode != Mode::Owned;
            (ty, mode) = self
                .cx
                .program
                .records
                .iter()
                .find(|r| r.name.0 == ty)
                .and_then(|r| r.fields.iter().find(|(f, _)| f.0 == field))
                .map(|(_, t)| (t.name.0.clone(), t.mode))
                .ok_or_else(|| (n.1, format!("unknown field '{field}'")))?;
        }
        Ok((ty, mode, through_borrow))
    }
    fn borrow(&self, n: &Name, m: Mode) -> Result<Value> {
        let id = self.local(n)?;
        if m == Mode::Exclusive && !self.slots[id].mutable {
            return Err((n.1, "cannot mutably borrow immutable binding".into()));
        }
        Ok(Value::Borrow(id, n.1, m))
    }
    fn call(&self, n: &Name, args: &[Expr]) -> Result<(usize, Vec<Value>, Option<Ty>, Mode)> {
        let &id = self
            .cx
            .functions
            .get(&n.0)
            .ok_or_else(|| (n.1, format!("unknown function '{}'", n.0)))?;
        let f = &self.cx.program.functions[id];
        if args.len() != f.params.len() {
            return Err((
                n.1,
                format!(
                    "'{}' expects {} arguments, got {}",
                    n.0,
                    f.params.len(),
                    args.len()
                ),
            ));
        }
        let mut values = vec![];
        for (arg, (_, t)) in args.iter().zip(&f.params) {
            let (actual, mode, mut pack) = self.pack(arg, n.1)?;
            if mode != t.mode {
                return Err((
                    n.1,
                    if mode == Mode::Owned {
                        "expected explicit reference argument"
                    } else {
                        "argument borrow mode does not match parameter"
                    }
                    .into(),
                ));
            }
            if t.name.0 != actual {
                return Err((n.1, format!("expected {}, found {actual}", t.name.0)));
            }
            values.append(&mut pack);
        }
        let ty = f
            .result
            .as_ref()
            .map(|t| self.cx.scalar(t))
            .transpose()?
            .flatten();
        Ok((
            id,
            values,
            ty,
            f.result.as_ref().map_or(Mode::Owned, |t| t.mode),
        ))
    }
    fn pack(&self, e: &Expr, s: Span) -> Result<(String, Mode, Vec<Value>)> {
        match e {
            Expr::Record(n, fields) => {
                let r = self
                    .cx
                    .program
                    .records
                    .iter()
                    .find(|r| r.name.0 == n.0)
                    .ok_or_else(|| (n.1, "unknown record".into()))?;
                if fields.len() != r.fields.len() {
                    return Err((n.1, "incorrect field count".into()));
                }
                // Keep source evaluation order even when the literal lists fields
                // in a different order from the type declaration.
                let mut values = vec![];
                let mut seen = HashSet::new();
                for (field, v) in fields {
                    let (index, (_, t)) = r
                        .fields
                        .iter()
                        .enumerate()
                        .find(|(_, (f, _))| f.0 == field.0)
                        .ok_or_else(|| (field.1, format!("unknown field '{}'", field.0)))?;
                    if !seen.insert(index) {
                        return Err((field.1, "duplicate field initializer".into()));
                    }
                    let (ty, m, pack) = self.pack(v, field.1)?;
                    if ty != t.name.0 || m != t.mode {
                        return Err((field.1, format!("expected {:?} {}", t.mode, t.name.0)));
                    }
                    values.push((index, pack));
                }
                Ok((n.0.clone(), Mode::Owned, vec![Value::Record(values)]))
            }
            Expr::Local(n) | Expr::Move(n) | Expr::Clone(n) | Expr::Borrow(n, _) => {
                let (ty, _, _) = self.place(n)?;
                let mode = if let Expr::Borrow(_, m) = e {
                    *m
                } else {
                    Mode::Owned
                };
                let mut values = vec![];
                let layout = &self.cx.layouts[&ty];
                for (suffix, t, field_mode, _) in layout {
                    let field = (format!("{}{suffix}", n.0), n.1);
                    let i = self.local(&field)?;
                    let mut whole = false;
                    let mut protected = false;
                    for (d, path) in self.drops.iter().zip(&self.paths) {
                        if !(d.start..d.start + d.len).contains(&i) {
                            continue;
                        }
                        if n.0 == *path || path.starts_with(&format!("{}.", n.0)) {
                            whole = true
                        } else {
                            protected = true
                        }
                    }
                    values.push(match e {
                        Expr::Borrow(_, m) => self.borrow(
                            &field,
                            if *field_mode == Mode::Shared {
                                Mode::Shared
                            } else {
                                *m
                            },
                        )?,
                        Expr::Clone(_) if *field_mode == Mode::Exclusive => {
                            return Err((n.1, "cannot clone exclusive reference".into()));
                        }
                        Expr::Move(_) if *field_mode == Mode::Shared => Value::Transfer(i, n.1),
                        _ if *field_mode == Mode::Shared => self.borrow(&field, Mode::Shared)?,
                        _ if *field_mode == Mode::Exclusive => Value::Transfer(i, n.1),
                        Expr::Move(_) if protected => {
                            return Err((n.1, "partial move from class with destructor".into()));
                        }
                        Expr::Local(_)
                            if protected && (whole || (*t == Ty::String && !suffix.is_empty())) =>
                        {
                            return Err((n.1, "partial move from class with destructor".into()));
                        }
                        Expr::Local(_) if protected && *t == Ty::String => {
                            return Err((n.1, "partial move from class with destructor".into()));
                        }
                        Expr::Local(_) if whole => Value::Move(i, n.1),
                        Expr::Move(_) => Value::Move(i, n.1),
                        Expr::Clone(_) if *t == Ty::String => Value::Clone(i, n.1),
                        _ => Value::Local(i, n.1),
                    });
                }
                Ok((ty, mode, values))
            }
            Expr::Call(n, args) => {
                let (id, args, ty, m) = self.call(n, args)?;
                if let Some(t) = &self.cx.program.functions[id].result
                    && ty.is_none()
                {
                    let name = t.name.0.clone();
                    let count = self.cx.layouts[&name].len();
                    return Ok((name, m, vec![Value::RecordCall(id, args, count)]));
                }
                Ok((
                    scalar_name(ty.ok_or_else(|| (n.1, format!("'{}' returns void", n.0)))?),
                    m,
                    vec![Value::Call(id, args)],
                ))
            }
            Expr::Boolean(b) => Ok(("boolean".into(), Mode::Owned, vec![Value::Boolean(*b)])),
            Expr::Number(n) => Ok(("int".into(), Mode::Owned, vec![Value::Literal(*n)])),
            Expr::String(v) => Ok(("string".into(), Mode::Owned, vec![Value::String(v.clone())])),
            Expr::Add(a, b) | Expr::Compare(_, a, b) => {
                let a = Box::new(self.integer(a, s)?);
                let b = Box::new(self.integer(b, s)?);
                Ok((
                    if matches!(e, Expr::Compare(..)) {
                        "boolean"
                    } else {
                        "int"
                    }
                    .into(),
                    Mode::Owned,
                    vec![if let Expr::Compare(op, _, _) = e {
                        Value::Compare(*op, a, b)
                    } else {
                        Value::Add(a, b)
                    }],
                ))
            }
        }
    }
    fn scalar(&self, e: &Expr, s: Span) -> Result<(Ty, Value)> {
        let (ty, mode, mut pack) = self.pack(e, s)?;
        if mode != Mode::Owned {
            return Err((s, "expected owned value, found reference".into()));
        }
        if !self.cx.layouts[&ty][0].0.is_empty() {
            return Err((s, "expected scalar value".into()));
        }
        Ok((self.cx.layouts[&ty][0].1, pack.pop().unwrap()))
    }
    fn condition(&self, e: &Expr) -> Result<Value> {
        let (t, v) = self.scalar(e, self.span)?;
        expect(Ty::Boolean, t, self.span)?;
        Ok(v)
    }
    fn integer(&self, e: &Expr, s: Span) -> Result<Value> {
        let (t, v) = self.scalar(e, s)?;
        expect(Ty::Int, t, s)?;
        Ok(v)
    }
    fn block(&mut self, body: &[Statement]) -> Result<Vec<Action>> {
        let saved = (self.locals.clone(), self.types.clone());
        let mut actions = vec![];
        for stmt in body {
            match stmt {
                Statement::Bind(m, n, ann, expr) => {
                    let init = expr.as_ref().map(|e| self.pack(e, n.1)).transpose()?;
                    let (name, mode) = if let Some(t) = ann {
                        if !t.args.is_empty() || t.lifetime.is_some() {
                            return Err((n.1, "local reference lifetimes are inferred".into()));
                        }
                        (t.name.clone(), t.mode)
                    } else if let Some((ty, mode, _)) = &init {
                        ((ty.clone(), n.1), *mode)
                    } else {
                        return Err((n.1, "uninitialized binding requires a type".into()));
                    };
                    if init.is_none() && mode != Mode::Owned {
                        return Err((n.1, "reference requires initializer".into()));
                    }
                    let ids = self.bind(n, &name, mode, *m)?;
                    actions.push(Action::Declare(ids.clone(), init.is_some()));
                    if let Some((ty, actual, values)) = init {
                        if ty != name.0 || actual != mode {
                            return Err((
                                n.1,
                                format!("expected {} with matching ownership, found {ty}", name.0),
                            ));
                        }
                        actions.push(Action::Set(ids, values, n.1));
                    }
                }
                Statement::Assign(n, add, e) => {
                    let (ty, binding, through_borrow) = self.place(n)?;
                    let (actual, mode, values) = self.pack(e, n.1)?;
                    if ty != actual || (*add && mode != Mode::Owned) {
                        return Err((n.1, format!("expected {ty}, found {actual}")));
                    }
                    let ids = self.cx.layouts[&ty]
                        .iter()
                        .map(|(suffix, ..)| self.local(&(format!("{}{suffix}", n.0), n.1)))
                        .collect::<Result<Vec<_>>>()?;
                    if mode != Mode::Owned {
                        if through_borrow {
                            return Err((
                                n.1,
                                "cannot replace references through borrowed storage".into(),
                            ));
                        }
                        if binding != mode || ids.iter().any(|&i| !self.slots[i].rebind) {
                            return Err((
                                n.1,
                                "cannot rebind immutable binding or change reference mode".into(),
                            ));
                        }
                        actions.push(Action::Pin(ids, values, n.1));
                        continue;
                    }
                    let values = if *add {
                        if ty != "int" {
                            return Err((n.1, format!("expected int, found {ty}")));
                        }
                        vec![Value::Add(
                            Box::new(Value::Local(ids[0], n.1)),
                            Box::new(values.into_iter().next().unwrap()),
                        )]
                    } else {
                        values
                    };
                    let pins: Vec<_> = self.cx.layouts[&ty]
                        .iter()
                        .zip(&ids)
                        .filter_map(|(field, &i)| (field.2 != Mode::Owned).then_some(i))
                        .collect();
                    if !pins.is_empty() && (through_borrow || binding != Mode::Owned) {
                        return Err((
                            n.1,
                            "cannot replace references through borrowed storage".into(),
                        ));
                    }
                    let mut drops = vec![];
                    let mut required = vec![];
                    for (d, path) in self.drops.iter().zip(&self.paths) {
                        if !(d.start..d.start + d.len).contains(&ids[0]) && !ids.contains(&d.start)
                        {
                            continue;
                        }
                        if n.0 == *path || path.starts_with(&format!("{}.", n.0)) {
                            if pins.contains(&d.start) {
                                continue;
                            }
                            if self.slots[d.start].mode == Mode::Shared {
                                return Err((
                                    n.1,
                                    "cannot replace class through immutable binding".into(),
                                ));
                            }
                            drops.push(*d)
                        } else {
                            required.push(d.start)
                        }
                    }
                    actions.push(Action::Replace(ids, values, n.1, pins, drops, required));
                }
                Statement::Print(s, e) => {
                    if !self.cx.program.io {
                        return Err((*s, "io.println requires @bake(std.io)".into()));
                    }
                    // Printing a leaf observes it even when moving it is forbidden.
                    if let Expr::Local(n) = e
                        && let Some(&i) = self.locals.get(&n.0)
                    {
                        actions.push(Action::Print(self.slots[i].ty, Value::Local(i, n.1)));
                        continue;
                    }
                    let (ty, mode, mut values) = self.pack(e, *s)?;
                    let layout = &self.cx.layouts[&ty];
                    if !layout[0].0.is_empty() {
                        return Err((*s, "expected scalar value".into()));
                    }
                    let value = values.pop().unwrap();
                    actions.push(if mode == Mode::Owned {
                        Action::Print(layout[0].1, value)
                    } else {
                        Action::PrintReference(layout[0].1, value)
                    });
                }
                Statement::Return(s, None) => {
                    if self.result.is_some() || self.record.is_some() {
                        return Err((*s, "missing return value".into()));
                    }
                    actions.push(Action::Return(None, *s));
                }
                Statement::Return(s, Some(e)) => {
                    if let Some(expected) = &self.record {
                        let arg = match e {
                            Expr::Local(n) if self.output != Mode::Owned => {
                                Expr::Borrow(n.clone(), self.output)
                            }
                            _ => e.clone(),
                        };
                        let (ty, m, pack) = self.pack(&arg, *s)?;
                        if &ty != expected || m != self.output {
                            return Err((
                                *s,
                                format!("expected {expected} with matching ownership"),
                            ));
                        }
                        actions.push(Action::ReturnRecord(pack));
                        continue;
                    }
                    let ty = self
                        .result
                        .ok_or_else(|| (*s, "cannot return a value from a void function".into()))?;
                    let v = if self.output == Mode::Owned {
                        let (actual, v) = self.scalar(e, *s)?;
                        expect(ty, actual, *s)?;
                        v
                    } else {
                        let arg = if let Expr::Local(n) = e {
                            Expr::Borrow(n.clone(), self.output)
                        } else {
                            e.clone()
                        };
                        let (actual, m, mut pack) = self.pack(&arg, *s)?;
                        if actual != scalar_name(ty) || m != self.output {
                            return Err((*s, "reference return type mismatch".into()));
                        }
                        pack.pop().unwrap()
                    };
                    actions.push(Action::Return(Some(v), *s));
                }
                Statement::Call(n, args) => {
                    let (i, a, t, m) = self.call(n, args)?;
                    if let Some(ann) = &self.cx.program.functions[i].result
                        && t.is_none()
                    {
                        let temp = (format!("$discard{}", self.slots.len()), n.1);
                        let ids = self.bind(&temp, &ann.name, m, false)?;
                        let count = ids.len();
                        actions.push(Action::Temporary(
                            ids,
                            vec![Value::RecordCall(i, a, count)],
                            n.1,
                        ));
                    } else {
                        actions.push(Action::Call(i, a, t, m));
                    }
                }
                Statement::If(c, t, e) => actions.push(Action::If(
                    self.condition(c)?,
                    self.block(t)?,
                    self.block(e)?,
                )),
                Statement::Block(b) => actions.push(Action::Block(self.block(b)?)),
                Statement::While(c, b) => actions.push(Action::Loop(
                    c.as_ref().map(|e| self.condition(e)).transpose()?,
                    self.block(b)?,
                    None,
                )),
                Statement::Jump(s, br) => actions.push(Action::Jump(*br, *s)),
                Statement::For(n, start, end, inclusive, b) => {
                    let lo = self.integer(start, n.1)?;
                    let hi = self.integer(end, n.1)?;
                    let hidden = self.slots.len();
                    for name in ["$counter", "$limit"] {
                        self.slots.push(Slot {
                            name: name.into(),
                            ty: Ty::Int,
                            mode: Mode::Owned,
                            mutable: true,
                            embedded: false,
                            rebind: false,
                        });
                    }
                    let i = self.bind(n, &("int".into(), n.1), Mode::Owned, false)?[0];
                    let mut body = vec![
                        Action::Declare(vec![i], true),
                        Action::Set(vec![i], vec![Value::Local(hidden, n.1)], n.1),
                    ];
                    body.extend(self.block(b)?);
                    self.locals.remove(&n.0);
                    self.types.remove(&n.0);
                    let op = if *inclusive {
                        Comparison::Le
                    } else {
                        Comparison::Lt
                    };
                    let test = Value::Compare(
                        op,
                        Box::new(Value::Local(hidden, n.1)),
                        Box::new(Value::Local(hidden + 1, n.1)),
                    );
                    actions.push(Action::Block(vec![
                        Action::Declare(vec![hidden, hidden + 1], true),
                        Action::Set(vec![hidden, hidden + 1], vec![lo, hi], n.1),
                        Action::Loop(Some(test), body, Some((hidden, hidden + 1, *inclusive))),
                    ]));
                }
            }
        }
        (self.locals, self.types) = saved;
        Ok(actions)
    }
}

pub fn resolve(p: &syntax::Program) -> Result<Vec<Function>> {
    let mut layouts = HashMap::from([
        (
            "boolean".into(),
            vec![(String::new(), Ty::Boolean, Mode::Owned, None)],
        ),
        (
            "int".into(),
            vec![(String::new(), Ty::Int, Mode::Owned, None)],
        ),
        (
            "string".into(),
            vec![(String::new(), Ty::String, Mode::Owned, None)],
        ),
    ]);
    let mut names = HashSet::new();
    for r in &p.records {
        let mut lt = HashSet::new();
        if r.lifetimes.iter().any(|l| !lt.insert(&l.0)) {
            return Err((r.name.1, "duplicate lifetime".into()));
        }
        if r.name.0 == "boolean" || !names.insert(&r.name.0) {
            return Err((r.name.1, "duplicate record".into()));
        }
        layout(p, &r.name, &mut layouts, &mut HashSet::new())?;
    }
    let mut cx = Context {
        program: p,
        functions: HashMap::new(),
        layouts,
    };
    for (i, f) in p.functions.iter().enumerate() {
        if cx.functions.insert(f.name.0.clone(), i).is_some() {
            return Err((f.name.1, format!("duplicate function '{}'", f.name.0)));
        }
        if f.name.0 == "main" && (!f.params.is_empty() || f.result.is_some()) {
            return Err((f.name.1, "MVP entry point must be declare main()".into()));
        }
    }
    if !cx.functions.contains_key("main") {
        return Err(((0..0).into(), "missing main function".into()));
    }
    let mut functions = vec![];
    for f in &p.functions {
        let span = f.name.1;
        let result = f
            .result
            .as_ref()
            .map(|t| cx.scalar(t))
            .transpose()?
            .flatten();
        let output = f.result.as_ref().map_or(Mode::Owned, |t| t.mode);
        let record = f
            .result
            .as_ref()
            .filter(|_| result.is_none())
            .map(|t| t.name.0.clone());
        let mut scope = Scope {
            drops: vec![],
            paths: vec![],
            record: record.clone(),
            cx: &cx,
            locals: HashMap::new(),
            types: HashMap::new(),
            slots: vec![],
            result,
            output,
            span,
        };
        let mut declared = HashSet::new();
        for (l, s) in &f.lifetimes {
            if !declared.insert(l) {
                return Err((*s, "duplicate lifetime".into()));
            }
        }
        for t in f.params.iter().map(|(_, t)| t).chain(f.result.iter()) {
            for (l, s) in t.lifetime.iter().chain(&t.args) {
                if !declared.contains(l) {
                    return Err((*s, format!("undeclared lifetime @{l}")));
                }
            }
        }
        // Close the declared outlives relation before selecting possible sources.
        let mut bounds = HashSet::new();
        for ((long, _), (short, s)) in &f.bounds {
            if !declared.contains(short) {
                return Err((*s, format!("undeclared lifetime @{short}")));
            }
            bounds.insert((long, short));
        }
        for mid in &declared {
            for a in &declared {
                for b in &declared {
                    if bounds.contains(&(*a, *mid)) && bounds.contains(&(*mid, *b)) {
                        bounds.insert((*a, *b));
                    }
                }
            }
        }
        let mut inputs = vec![];
        let mut groups = HashSet::new();
        for (n, t) in &f.params {
            let base = scope.slots.len();
            scope.bind(n, &t.name, t.mode, false)?;
            for (i, (_, _, mode, life)) in instantiate(p, t, cx.layout(&t.name)?)?
                .into_iter()
                .enumerate()
            {
                if mode != Mode::Owned {
                    let group = if t.mode != Mode::Owned {
                        base
                    } else {
                        base + i
                    };
                    groups.insert(group);
                    inputs.push((base + i, mode, life));
                }
            }
        }
        let mut sources = vec![];
        let mut modes = vec![];
        if let Some(t) = &f.result {
            for (_, _, mode, life) in instantiate(p, t, cx.layout(&t.name)?)? {
                modes.push(mode);
                let mut allowed = vec![];
                if mode != Mode::Owned {
                    for (i, m, input) in &inputs {
                        let matches = life.as_ref().is_none_or(|l| {
                            input
                                .as_ref()
                                .is_some_and(|x| x == l || bounds.contains(&(x, l)))
                        });
                        if matches && (mode == Mode::Shared || *m == Mode::Exclusive) {
                            allowed.push(*i)
                        }
                    }
                    if allowed.is_empty() || (life.is_none() && groups.len() != 1) {
                        return Err((
                            span,
                            "returned reference needs an unambiguous input lifetime".into(),
                        ));
                    }
                }
                sources.push(allowed);
            }
        }
        let params = scope.slots.len();
        let body = scope.block(&f.body)?;
        functions.push(Function {
            main: f.name.0 == "main",
            params,
            result,
            sources,
            modes,
            drops: scope.drops,
            record: record.map_or_else(Vec::new, |name| {
                cx.layouts[&name].iter().map(|f| f.1).collect()
            }),
            slots: scope.slots,
            body,
            span,
        });
    }
    Ok(functions)
}
