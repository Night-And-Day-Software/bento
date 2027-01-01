//! Resolve source places to independent leaf slots. A record operation evaluates
//! all its operands before writing any destination field.
mod contracts;
mod enums;
mod format;
mod generics;
mod heap;
pub use heap::HeapOp;
pub mod modules;
mod propagate;
use crate::ast::{self as syntax, Annotation, Error, Expr, Mode, Name, Op, Span, Statement, Ty};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub enum CType {
    Scalar(Ty),
    Struct(Vec<Ty>),
}
#[derive(Clone, Debug)]
pub struct CImport {
    pub symbol: String,
    pub fixed: Option<usize>,
    pub params: Vec<CType>,
    pub result: Option<CType>,
}
impl CImport {
    pub fn needs_bridge(&self) -> bool {
        self.fixed.is_some()
            || self
                .params
                .iter()
                .chain(&self.result)
                .any(|t| matches!(t, CType::Struct(_)))
    }
}
#[derive(Clone, Debug)]
pub struct Function {
    pub name: String,
    pub foreign: Option<CImport>,
    pub test: Option<String>,
    pub never: bool,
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
#[derive(Clone, Debug)]
pub struct Slot {
    pub embedded: bool,
    pub rebind: bool,
    pub name: String,
    pub ty: Ty,
    pub mode: Mode,
    pub mutable: bool,
}
#[derive(Clone, Debug)]
pub enum Action {
    RawStore(Ty, Value, Value),
    Heap(HeapOp, Vec<Ty>),
    Check(Value, Vec<Action>, Span),
    Panic(Value),
    Diverge(usize, Vec<Value>),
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
#[derive(Clone, Debug)]
pub enum Value {
    Callback(usize),
    RawLoad(Ty, Box<Value>),
    Offset(Ty, Box<Value>, Box<Value>),
    InactiveOwner(Ty),
    Format(Ty, syntax::Format, Box<Value>),
    JoinStrings(Vec<Value>),
    Boolean(bool),
    Literal(Ty, u128),
    StringEqual(Box<Value>, Box<Value>),
    StringData(Box<Value>),
    TakeUtf8(Box<Value>),
    KeyHash(Ty, Box<Value>),
    StringBytes(Box<Value>),
    StringConcat(Box<Value>, Box<Value>),
    Unary(Op, Ty, Box<Value>),
    Cast(Ty, Ty, Box<Value>),
    CString(String),
    String(String),
    Local(usize, Span),
    Clone(usize, Span),
    Move(usize, Span),
    Borrow(usize, Span, Mode),
    Transfer(usize, Span),
    Binary(Op, Ty, Box<Value>, Box<Value>),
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

// A checked entry has the same signature as the original function.
struct Callee<'a> {
    id: usize,
    definition: &'a syntax::Function,
}

type CheckedEntries = HashMap<(usize, Vec<usize>), usize>;

struct Context<'a> {
    checked: std::cell::RefCell<CheckedEntries>,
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
    for syntax::Field {
        name: field,
        annotation: t,
        ..
    } in &r.fields
    {
        if !names.insert(&field.0) {
            return Err((field.1, "duplicate field".into()));
        }
        for (l, s) in t.lifetime.iter().chain(&t.args) {
            if !r.lifetimes.iter().any(|x| x.0 == *l) {
                return Err((*s, format!("undeclared lifetime @{l}")));
            }
        }
        let inner = layout(p, &t.name, layouts, stack)?;
        if (n.0.starts_with("$array") || n.0.starts_with("$tuple"))
            && fields.len() + inner.len() > 1024
        {
            return Err((field.1, "aggregate layout exceeds 1024 scalar slots".into()));
        }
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
    unsafe_block: bool,
    owner: Option<&'a str>,
    drops: Vec<Destructor>,
    paths: Vec<String>,
    cx: &'a Context<'a>,
    locals: HashMap<String, usize>,
    constants: HashMap<usize, modules::compile::Constant>,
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
    t.name().into()
}
impl<'a> Scope<'a> {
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
        for syntax::Field {
            name: n,
            annotation: field,
            ..
        } in &r.fields
        {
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
                name: name.trim_end_matches(".$storage").to_owned(),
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
            let subscript = field
                .strip_prefix('$')
                .filter(|i| i.parse::<u128>().is_ok());
            if subscript.is_some() && !ty.starts_with("$array") {
                return Err((n.1, "indexing requires an array".into()));
            }
            let r = self
                .cx
                .program
                .records
                .iter()
                .find(|r| r.name.0 == ty)
                .ok_or_else(|| (n.1, format!("unknown field '{field}'")))?;
            let index = r
                .fields
                .iter()
                .position(|f| f.name.0 == field)
                .ok_or_else(|| {
                    let message = if let Some(i) = subscript {
                        format!(
                            "array index {i} out of bounds for length {}",
                            r.fields.len()
                        )
                    } else if field.parse::<u128>().is_ok() {
                        format!("invalid tuple index .{field}")
                    } else {
                        format!("unknown field '{field}'")
                    };
                    (n.1, message)
                })?;
            self.access(r, index, n.1)?;
            let t = &r.fields[index].annotation;
            (ty, mode) = (t.name.0.clone(), t.mode);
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
    fn access(&self, r: &syntax::Record, index: usize, s: Span) -> Result<()> {
        if !r.fields[index].public && self.owner != Some(&r.name.0) {
            return Err((s, format!("private field '{}'", r.fields[index].name.0)));
        }
        Ok(())
    }
    fn target(&self, n: &Name) -> Result<(usize, Option<Expr>)> {
        let mut receiver = None;
        let key = if let Some((base, method)) = n.0.rsplit_once('.') {
            let ty = if self.types.contains_key(base.split('.').next().unwrap()) {
                let place = (base.to_owned(), n.1);
                let ty = self.place(&place)?.0;
                receiver = Some(place);
                ty
            } else if base == "Self" {
                self.owner.unwrap_or(base).into()
            } else {
                base.into()
            };
            format!("{ty}.{method}")
        } else {
            n.0.clone()
        };
        let &id = self
            .cx
            .functions
            .get(&key)
            .ok_or_else(|| (n.1, format!("unknown function '{key}'")))?;
        let f = &self.cx.program.functions[id];
        if key.ends_with(".drop") {
            return Err((n.1, "cannot call destructor explicitly".into()));
        }
        if f.owner.is_some() && !f.public && self.owner != f.owner.as_deref() {
            return Err((n.1, format!("private method '{key}'")));
        }
        let param = f
            .params
            .first()
            .filter(|(p, _)| p.0 == "self" && f.owner.is_some());
        let arg = match (receiver, param) {
            (Some(place), Some((_, t))) => Some(if t.mode == Mode::Owned {
                Expr::Local(place)
            } else {
                Expr::Borrow(place, t.mode)
            }),
            (None, None) => None,
            _ => return Err((n.1, "method receiver mismatch".into())),
        };
        Ok((id, arg))
    }
    fn call(&self, n: &Name, args: &[Expr]) -> Result<(Callee<'a>, Vec<Value>, Option<Ty>, Mode)> {
        let (id, receiver) = self.target(n)?;
        let f = &self.cx.program.functions[id];
        if f.foreign.is_some() && !self.unsafe_block {
            return Err((n.1, "foreign call requires an unsafe block".into()));
        }
        let args = receiver.iter().chain(args).collect::<Vec<_>>();
        if args.len() != f.params.len() {
            return Err((
                n.1,
                format!(
                    "'{}' expects {} arguments, got {}",
                    n.0.strip_suffix(".call").unwrap_or(&n.0),
                    f.params.len() - receiver.iter().len(),
                    args.len() - receiver.iter().len()
                ),
            ));
        }
        let mut values = vec![];
        for (arg, (_, t)) in args.iter().zip(&f.params) {
            let (actual, mode, mut pack) = self.typed(arg, n.1, Ty::parse(&t.name.0))?;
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
        let pending = modules::compile::check_call(self, f, &args, n.1)?;
        // Share one checked entry for calls with the same unresolved conditions.
        let id = if pending.is_empty() {
            id
        } else {
            let mut entries = self.cx.checked.borrow_mut();
            let next = self.cx.program.functions.len() + entries.len();
            *entries.entry((id, pending)).or_insert(next)
        };
        let ty = f
            .result
            .as_ref()
            .map(|t| self.cx.scalar(t))
            .transpose()?
            .flatten();
        Ok((
            Callee { id, definition: f },
            values,
            ty,
            f.result.as_ref().map_or(Mode::Owned, |t| t.mode),
        ))
    }
    fn pack(&self, e: &Expr, s: Span) -> Result<(String, Mode, Vec<Value>)> {
        self.typed(e, s, None)
    }
    fn wrapping(&self, n: &Name) -> Option<(Name, Ty, Op)> {
        let (base, method) = n.0.rsplit_once('.')?;
        let op = match method {
            "wrapping_add" => Op::WrapAdd,
            "wrapping_sub" => Op::WrapSub,
            "wrapping_mul" => Op::WrapMul,
            _ => return None,
        };
        let place = (base.into(), n.1);
        let ty = Ty::parse(&self.place(&place).ok()?.0).filter(|t| t.integer())?;
        Some((place, ty, op))
    }
    fn typed(&self, e: &Expr, s: Span, hint: Option<Ty>) -> Result<(String, Mode, Vec<Value>)> {
        if let Some(value) = self.constructor(e)? {
            return Ok(value);
        }
        match e {
            Expr::Record(n, fields) => {
                let name = if n.0 == "Self" {
                    self.owner.unwrap_or("Self")
                } else {
                    &n.0
                };
                let r = self
                    .cx
                    .program
                    .records
                    .iter()
                    .find(|r| r.name.0 == name)
                    .ok_or_else(|| (n.1, "unknown record".into()))?;
                if !r.variants.is_empty() {
                    return Err((n.1, "expected enum variant constructor".into()));
                }
                // Keep source evaluation order even when the literal lists fields
                // in a different order from the type declaration.
                let mut values = vec![];
                let mut seen = HashSet::new();
                for (field, v) in fields {
                    let (index, syntax::Field { annotation: t, .. }) = r
                        .fields
                        .iter()
                        .enumerate()
                        .find(|(_, f)| f.name.0 == field.0)
                        .ok_or_else(|| (field.1, format!("unknown field '{}'", field.0)))?;
                    if !seen.insert(index) {
                        return Err((field.1, "duplicate field initializer".into()));
                    }
                    self.access(r, index, field.1)?;
                    let (ty, m, pack) = self.typed(v, field.1, Ty::parse(&t.name.0))?;
                    if ty != t.name.0 || m != t.mode {
                        return Err((field.1, format!("expected {:?} {}", t.mode, t.name.0)));
                    }
                    values.push((index, pack));
                }
                for (
                    index,
                    syntax::Field {
                        name: field,
                        annotation: t,
                        default,
                        ..
                    },
                ) in r.fields.iter().enumerate()
                {
                    if !seen.contains(&index) {
                        let default = default.as_ref().ok_or_else(|| {
                            (n.1, format!("incorrect field count, missing '{}'", field.0))
                        })?;
                        let (_, _, pack) = self.typed(default, field.1, Ty::parse(&t.name.0))?;
                        values.push((index, pack));
                    }
                }
                Ok((name.into(), Mode::Owned, vec![Value::Record(values)]))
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
                            if matches!(e, Expr::Clone(_))
                                && self
                                    .cx
                                    .program
                                    .records
                                    .iter()
                                    .any(|r| r.move_only && r.destructor == Some(d.function))
                            {
                                return Err((n.1, "cannot clone a socket owner".into()));
                            }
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
                            if protected && (whole || (t.is_owner() && !suffix.is_empty())) =>
                        {
                            return Err((n.1, "partial move from class with destructor".into()));
                        }
                        Expr::Local(_) if protected && t.is_owner() => {
                            return Err((n.1, "partial move from class with destructor".into()));
                        }
                        Expr::Local(_) if whole => Value::Move(i, n.1),
                        Expr::Move(_) => Value::Move(i, n.1),
                        Expr::Clone(_) if t.is_owner() => Value::Clone(i, n.1),
                        _ => Value::Local(i, n.1),
                    });
                }
                Ok((ty, mode, values))
            }
            Expr::Call(n, args) if n.0 == "c_callback" => {
                if !self.unsafe_block {
                    return Err((n.1, "C callback requires an unsafe block".into()));
                }
                let [Expr::Local(target)] = args.as_slice() else {
                    return Err((n.1, "expected a named callback function".into()));
                };
                let (id, _) = self.target(target)?;
                let f = &self.cx.program.functions[id];
                if f.owner.is_some()
                    || f.foreign.is_some()
                    || f.name.0 == "main"
                    || f.never
                    || f.test.is_some()
                    || !f.hybrid_conditions.is_empty()
                    || !f.params.iter().map(|(_, t)| t).chain(&f.result).all(|t| {
                        t.mode == Mode::Owned && Ty::parse(&t.name.0).is_some_and(Ty::c_abi)
                    })
                {
                    return Err((target.1, "unsupported C callback signature".into()));
                }
                Ok(("usize".into(), Mode::Owned, vec![Value::Callback(id)]))
            }
            Expr::Call(n, args) if matches!(n.0.as_str(), "#load" | "ptr_offset") => {
                let Some((ptr, rest)) = args.split_first() else {
                    return Err((n.1, "expected a pointer".into()));
                };
                let (ty, p, value) = self.raw_pointer(ptr, n.1)?;
                let (out, result) = match (n.0.as_str(), rest) {
                    ("#load", []) => (p.element, Value::RawLoad(ty, Box::new(value))),
                    ("ptr_offset", [index]) => {
                        let (it, i) = self.scalar_hint(index, n.1, Some(Ty::Usize))?;
                        expect(Ty::Usize, it, n.1)?;
                        (ty, Value::Offset(ty, Box::new(value), Box::new(i)))
                    }
                    _ => return Err((n.1, "ptr_offset expects a pointer and a usize".into())),
                };
                Ok((out.name().into(), Mode::Owned, vec![result]))
            }
            Expr::Call(n, args) if n.0 == "#key_hash" => {
                let [a] = args.as_slice() else {
                    return Err((n.1, "expected one key".into()));
                };
                let (name, mode, mut values) = self.pack(a, n.1)?;
                let Some(ty) = Ty::parse(&name).filter(|t| *t != Ty::Heap && mode == Mode::Shared)
                else {
                    return Err((n.1, "expected a shared scalar collection key".into()));
                };
                Ok((
                    "int".into(),
                    Mode::Owned,
                    vec![Value::KeyHash(ty, Box::new(values.pop().unwrap()))],
                ))
            }
            Expr::Call(n, args) if matches!(n.0.as_str(), "#render" | "#interpolate") => {
                Ok(("string".into(), Mode::Owned, vec![self.render(n, args)?]))
            }
            Expr::Call(n, args)
                if matches!(
                    n.0.as_str(),
                    "#byte_count" | "#join_strings" | "#string_data" | "#take_utf8"
                ) =>
            {
                let loan = |e: &Expr| -> Result<Box<Value>> {
                    let (ty, mode, mut v) = self.pack(e, n.1)?;
                    if ty != "string" || mode != Mode::Shared {
                        return Err((n.1, "expected ref string".into()));
                    }
                    Ok(Box::new(v.pop().unwrap()))
                };
                let (ty, v) = match (n.0.as_str(), args.as_slice()) {
                    ("#string_data", [a]) => {
                        (Ty::parse("cstr").unwrap(), Value::StringData(loan(a)?))
                    }
                    ("#take_utf8", [a]) => {
                        let (ty, ptr) = self.scalar(a, n.1)?;
                        expect(Ty::parse("*mut u8").unwrap(), ty, n.1)?;
                        (Ty::String, Value::TakeUtf8(Box::new(ptr)))
                    }
                    ("#byte_count", [a]) => (Ty::Int, Value::StringBytes(loan(a)?)),
                    ("#join_strings", [a, b]) => {
                        (Ty::String, Value::StringConcat(loan(a)?, loan(b)?))
                    }
                    _ => return Err((n.1, "invalid string intrinsic".into())),
                };
                Ok((scalar_name(ty), Mode::Owned, vec![v]))
            }
            Expr::Call(n, args) => {
                if let Some((place, t, op)) = self.wrapping(n) {
                    let [rhs] = args.as_slice() else {
                        return Err((n.1, "wrapping arithmetic expects one argument".into()));
                    };
                    let (ty, v) = self.scalar_hint(rhs, n.1, Some(t))?;
                    expect(t, ty, n.1)?;
                    let lhs = Value::Local(self.local(&place)?, n.1);
                    return Ok((
                        scalar_name(t),
                        Mode::Owned,
                        vec![Value::Binary(op, t, Box::new(lhs), Box::new(v))],
                    ));
                }
                let (Callee { id, definition }, args, ty, m) = self.call(n, args)?;
                if let Some(t) = &definition.result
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
            Expr::CString(v) => {
                if v.contains('\0') {
                    return Err((s, "C string contains an interior NUL".into()));
                }
                Ok(("cstr".into(), Mode::Owned, vec![Value::CString(v.clone())]))
            }
            Expr::String(v) => Ok(("string".into(), Mode::Owned, vec![Value::String(v.clone())])),
            _ => {
                let (ty, value) = self.operation(e, s, hint)?;
                Ok((scalar_name(ty), Mode::Owned, vec![value]))
            }
        }
    }
    // A typed operand fixes the type of neighboring unsuffixed literals.
    fn known(&self, e: &Expr) -> Option<Ty> {
        match e {
            Expr::Local(n) | Expr::Move(n) | Expr::Clone(n) => Ty::parse(&self.place(n).ok()?.0),
            Expr::CString(_) => Ty::parse("cstr"),
            Expr::Call(n, _) if n.0 == "c_callback" => Some(Ty::Usize),
            Expr::Call(n, args) if n.0 == "ptr_offset" => self.known(args.first()?),
            Expr::Call(n, args) if n.0 == "#load" => match self.known(args.first()?)? {
                Ty::Ptr(p) => Some(p.element),
                _ => None,
            },
            Expr::Call(n, _) if matches!(n.0.as_str(), "#render" | "#interpolate") => {
                Some(Ty::String)
            }
            Expr::Call(n, _) => self.wrapping(n).map(|(_, ty, _)| ty).or_else(|| {
                Ty::parse(
                    &self.cx.program.functions[self.target(n).ok()?.0]
                        .result
                        .as_ref()?
                        .name
                        .0,
                )
            }),
            Expr::Cast(_, t) => Ty::parse(&t.0),
            Expr::Unary(_, v) => self.known(v),
            Expr::Binary(op, _, _) if op.comparison() || matches!(op, Op::And | Op::Or) => {
                Some(Ty::Boolean)
            }
            Expr::Binary(_, a, b) => self.known(a).or_else(|| self.known(b)),
            _ => None,
        }
    }
    fn has_decimal(e: &Expr) -> bool {
        match e {
            Expr::Decimal(_) => true,
            Expr::Binary(_, a, b) => Self::has_decimal(a) || Self::has_decimal(b),
            Expr::Unary(_, a) => Self::has_decimal(a),
            _ => false,
        }
    }
    fn equality_operand(&self, e: &Expr, s: Span, hint: Option<Ty>) -> Result<(Ty, Value)> {
        if let Expr::Local(n) = e
            && self.place(n)?.0 == "string"
        {
            return Ok((Ty::String, self.borrow(n, Mode::Shared)?));
        }
        self.scalar_hint(e, s, hint)
    }
    fn operation(&self, e: &Expr, s: Span, hint: Option<Ty>) -> Result<(Ty, Value)> {
        let literal = |ty, bits| Ok((ty, Value::Literal(ty, bits)));
        let number = |n: u128, negative: bool| {
            let t = hint.filter(|t| t.numeric()).unwrap_or(Ty::Int);
            if t.float() {
                if t == Ty::F32 && !(n as f32).is_finite() {
                    return Err((s, "out-of-range decimal".into()));
                }
                let sign = if negative { -1.0 } else { 1.0 };
                return if t == Ty::F32 {
                    literal(t, ((n as f32) * sign as f32).to_bits() as u128)
                } else {
                    literal(t, ((n as f64) * sign).to_bits() as u128)
                };
            }
            let max = (u128::MAX >> (128 - t.bits())) >> u32::from(t.signed());
            if negative && !t.signed() || n > max + u128::from(negative) {
                return Err((s, format!("out-of-range integer for {}", t.name())));
            }
            literal(t, if negative { n.wrapping_neg() } else { n })
        };
        match e {
            Expr::Number(n) => number(*n, false),
            Expr::Char(c) => literal(Ty::Char, *c as u128),
            Expr::Decimal(n) => {
                let bad = || (s, "out-of-range decimal".into());
                if hint == Some(Ty::F32) {
                    let v = n
                        .parse::<f32>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or_else(bad)?;
                    literal(Ty::F32, v.to_bits() as u128)
                } else {
                    let v = n
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or_else(bad)?;
                    literal(Ty::F64, v.to_bits() as u128)
                }
            }
            Expr::Cast(v, t) => {
                let (from, v) = self.scalar(v, s)?;
                let to = Ty::parse(&t.0)
                    .filter(|to| from.can_cast(*to))
                    .ok_or_else(|| {
                        (
                            t.1,
                            format!("invalid conversion from {} to {}", from.name(), t.0),
                        )
                    })?;
                if (from.pointer() || to.pointer()) && !self.unsafe_block {
                    return Err((t.1, "raw pointer cast requires an unsafe block".into()));
                }
                Ok((to, Value::Cast(from, to, Box::new(v))))
            }
            Expr::Unary(op, v) => {
                if *op == Op::Neg
                    && let Expr::Number(n) = **v
                {
                    return number(n, true);
                }
                let (t, v) = self.scalar_hint(v, s, hint)?;
                if !op.accepts(t) {
                    return Err((s, format!("invalid {op:?} operand {}", t.name())));
                }
                Ok((t, Value::Unary(*op, t, Box::new(v))))
            }
            Expr::Binary(op, a, b) => {
                let expected = self
                    .known(a)
                    .or_else(|| self.known(b))
                    .or(hint.filter(|_| !op.comparison()))
                    .or_else(|| Self::has_decimal(e).then_some(Ty::F64));
                if matches!(op, Op::Eq | Op::Ne)
                    && (expected == Some(Ty::String)
                        || matches!(**a, Expr::String(_))
                        || matches!(**b, Expr::String(_)))
                {
                    let (left, a) = self.equality_operand(a, s, expected)?;
                    let (right, b) = self.equality_operand(b, s, expected)?;
                    expect(Ty::String, left, s)?;
                    expect(Ty::String, right, s)?;
                    let equal = Value::StringEqual(Box::new(a), Box::new(b));
                    return Ok((
                        Ty::Boolean,
                        if *op == Op::Eq {
                            equal
                        } else {
                            Value::Unary(Op::Not, Ty::Boolean, Box::new(equal))
                        },
                    ));
                }
                let (ty, a) = self.scalar_hint(a, s, expected)?;
                let (rhs, b) = self.scalar_hint(b, s, Some(ty))?;
                expect(ty, rhs, s)?;
                if !op.accepts(ty) {
                    return Err((s, format!("invalid {op:?} operands for {}", ty.name())));
                }
                Ok((
                    if op.comparison() { Ty::Boolean } else { ty },
                    Value::Binary(*op, ty, Box::new(a), Box::new(b)),
                ))
            }
            _ => unreachable!(),
        }
    }
    fn raw_pointer(&self, e: &Expr, s: Span) -> Result<(Ty, &'static syntax::Pointer, Value)> {
        if !self.unsafe_block {
            return Err((s, "raw pointer access requires an unsafe block".into()));
        }
        let (ty, v) = self.scalar(e, s)?;
        let Ty::Ptr(p) = ty else {
            return Err((s, "expected a raw pointer".into()));
        };
        Ok((ty, p, v))
    }
    fn scalar(&self, e: &Expr, s: Span) -> Result<(Ty, Value)> {
        self.scalar_hint(e, s, None)
    }
    fn scalar_hint(&self, e: &Expr, s: Span, hint: Option<Ty>) -> Result<(Ty, Value)> {
        let (ty, mode, mut pack) = self.typed(e, s, hint)?;
        if mode != Mode::Owned {
            return Err((s, "expected owned value, found reference".into()));
        }
        let t = Ty::parse(&ty).ok_or_else(|| (s, "expected scalar value".into()))?;
        Ok((t, pack.pop().unwrap()))
    }
    fn condition(&self, e: &Expr) -> Result<Value> {
        let (t, v) = self.scalar(e, self.span)?;
        expect(Ty::Boolean, t, self.span)?;
        Ok(v)
    }
    fn block(&mut self, body: &[Statement]) -> Result<Vec<Action>> {
        let saved = (self.locals.clone(), self.types.clone());
        let mut actions = vec![];
        for stmt in body {
            let lowered = self.lower_statement(stmt, &mut actions)?;
            let stmt = lowered.as_ref().unwrap_or(stmt);
            match stmt {
                Statement::Closure(..) => unreachable!("closures expanded during parsing"),
                Statement::Match(s, e, arms) => actions.push(self.match_enum(*s, e, arms)?),
                Statement::Bind(m, n, ann, expr) => {
                    let init = expr
                        .as_ref()
                        .map(|e| {
                            self.typed(e, n.1, ann.as_ref().and_then(|t| Ty::parse(&t.name.0)))
                        })
                        .transpose()?;
                    let (name, mode) = if let Some(t) = ann {
                        if !t.args.is_empty() || t.lifetime.is_some() {
                            return Err((n.1, "local reference lifetimes are inferred".into()));
                        }
                        let mut name = t.name.clone();
                        if name.0 == "Self"
                            && let Some(owner) = self.owner
                        {
                            name.0 = owner.into()
                        }
                        (name, t.mode)
                    } else if let Some((ty, mode, _)) = &init {
                        ((ty.clone(), n.1), *mode)
                    } else {
                        return Err((n.1, "uninitialized binding requires a type".into()));
                    };
                    if init.is_none() && mode != Mode::Owned {
                        return Err((n.1, "reference requires initializer".into()));
                    }
                    // Key immutable values by slot, so leaving a scope cannot
                    // leak a constant into a later binding with the same name.
                    let constant = if !*m
                        && mode == Mode::Owned
                        && matches!(name.0.as_str(), "int" | "boolean")
                    {
                        expr.as_ref().and_then(|e| self.constant(e, n.1).ok())
                    } else {
                        None
                    };
                    let ids = self.bind(n, &name, mode, *m)?;
                    if let Some(value) =
                        constant.filter(|c| !matches!(c, modules::compile::Constant::Unknown))
                    {
                        self.constants.insert(ids[0], value);
                    }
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
                Statement::IndexedCall(..) | Statement::IndexedAssign(..) => {
                    unreachable!("indexed assignment lowered before type checking")
                }
                Statement::Assign(n, add, e) => {
                    let (ty, binding, through_borrow) = self.place(n)?;
                    let (actual, mode, values) = self.typed(e, n.1, Ty::parse(&ty))?;
                    if ty != actual || (add.is_some() && mode != Mode::Owned) {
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
                    let values = if let Some(op) = add {
                        let t = Ty::parse(&ty).filter(|t| t.numeric()).ok_or_else(|| {
                            (
                                n.1,
                                format!("expected int or other numeric type, found {ty}"),
                            )
                        })?;
                        vec![Value::Binary(
                            *op,
                            t,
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
                        self.place(n)?;
                        if self.slots[i].ty.pointer() {
                            return Err((*s, "cannot print a raw C pointer".into()));
                        }
                        actions.push(Action::Print(self.slots[i].ty, Value::Local(i, n.1)));
                        continue;
                    }
                    let (ty, mode, mut values) = self.pack(e, *s)?;
                    let layout = &self.cx.layouts[&ty];
                    if layout[0].1.pointer() {
                        return Err((*s, "cannot print a raw C pointer".into()));
                    }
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
                        let (actual, v) = self.scalar_hint(e, *s, Some(ty))?;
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
                Statement::Proof(s, ..) => {
                    return Err((
                        *s,
                        "proof must appear once at the start of a function".into(),
                    ));
                }
                Statement::Call(n, args) if n.0 == "#store" => {
                    let (ty, p, address) = self.raw_pointer(&args[0], n.1)?;
                    if !p.mutable {
                        return Err((n.1, "cannot write through a const pointer".into()));
                    }
                    let (actual, v) = self.scalar_hint(&args[1], n.1, Some(p.element))?;
                    expect(p.element, actual, n.1)?;
                    actions.push(Action::RawStore(ty, address, v));
                }
                Statement::Call(n, args) if n.0 == "panic" => {
                    let [message] = args.as_slice() else {
                        return Err((n.1, "panic expects one string".into()));
                    };
                    let (ty, value) = self.scalar(message, n.1)?;
                    expect(Ty::String, ty, n.1)?;
                    actions.push(Action::Panic(value));
                }
                Statement::Call(n, args) => {
                    let (Callee { id: i, definition }, a, t, m) = self.call(n, args)?;
                    if definition.never {
                        actions.push(Action::Diverge(i, a));
                    } else if let Some(ann) = &definition.result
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
                Statement::Unsafe(b) => {
                    let outer = self.unsafe_block;
                    self.unsafe_block = true;
                    let body = self.block(b)?;
                    self.unsafe_block = outer;
                    actions.push(Action::Block(body));
                }
                Statement::Block(b) => actions.push(Action::Block(self.block(b)?)),
                Statement::While(c, b) => actions.push(Action::Loop(
                    c.as_ref().map(|e| self.condition(e)).transpose()?,
                    self.block(b)?,
                    None,
                )),
                Statement::Jump(s, br) => actions.push(Action::Jump(*br, *s)),
                Statement::For(n, start, end, inclusive, b) => {
                    let hint = self.known(start).or_else(|| self.known(end));
                    let (ty, lo) = self.scalar_hint(start, n.1, hint)?;
                    if !ty.integer() {
                        return Err((n.1, "expected integer range".into()));
                    }
                    let (rhs, hi) = self.scalar_hint(end, n.1, Some(ty))?;
                    expect(ty, rhs, n.1)?;
                    let hidden = self.slots.len();
                    for name in ["$counter", "$limit"] {
                        self.slots.push(Slot {
                            name: name.into(),
                            ty,
                            mode: Mode::Owned,
                            mutable: true,
                            embedded: false,
                            rebind: false,
                        });
                    }
                    let i = self.bind(n, &(scalar_name(ty), n.1), Mode::Owned, false)?[0];
                    let mut body = vec![
                        Action::Declare(vec![i], true),
                        Action::Set(vec![i], vec![Value::Local(hidden, n.1)], n.1),
                    ];
                    body.extend(self.block(b)?);
                    self.locals.remove(&n.0);
                    self.types.remove(&n.0);
                    let op = if *inclusive { Op::Le } else { Op::Lt };
                    let test = Value::Binary(
                        op,
                        ty,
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
    resolve_module(p, true)
}

pub fn resolve_module(p: &syntax::Program, require_main: bool) -> Result<Vec<Function>> {
    for f in &p.functions {
        if f.foreign.is_some() && !f.generics.is_empty() {
            return Err((f.name.1, "C declarations cannot be generic".into()));
        }
    }
    let concrete = generics::expand(p)?;
    let p = &concrete;
    let mut layouts = Ty::ALL
        .into_iter()
        .chain(Ty::POINTERS.iter().copied())
        .chain([Ty::Heap])
        .map(|t| (scalar_name(t), vec![(String::new(), t, Mode::Owned, None)]))
        .collect::<HashMap<_, _>>();
    let mut names = HashSet::new();
    for r in &p.records {
        let mut lt = HashSet::new();
        if r.lifetimes.iter().any(|l| !lt.insert(&l.0)) {
            return Err((r.name.1, "duplicate lifetime".into()));
        }
        if r.fields.is_empty() {
            return Err((r.name.1, "expected at least one field".into()));
        }
        if matches!(
            r.name.0.as_str(),
            "Self" | "number" | "i64" | "void" | "never"
        ) || Ty::parse(&r.name.0).is_some()
            || !names.insert(&r.name.0)
        {
            return Err((r.name.1, "duplicate record".into()));
        }
        layout(p, &r.name, &mut layouts, &mut HashSet::new())?;
    }
    enums::validate(p, &layouts)?;
    let mut cx = Context {
        checked: Default::default(),
        program: p,
        functions: HashMap::new(),
        layouts,
    };
    for (i, f) in p.functions.iter().enumerate() {
        if let Some(owner) = &f.owner {
            let r = p.records.iter().find(|r| r.name.0 == *owner).unwrap();
            for (i, (n, t)) in f.params.iter().enumerate() {
                if n.0 == "self" && (i != 0 || t.name.0 != *owner) {
                    return Err((
                        n.1,
                        "self must be the first parameter with type Self".into(),
                    ));
                }
            }
            if f.name.0.ends_with(".drop")
                && (!r.class
                    || f.public
                    || f.never
                    || f.result.is_some()
                    || !matches!(&f.params[..],[(n,t)] if n.0=="self"&&t.mode==Mode::Exclusive))
            {
                return Err((f.name.1, "expected declare drop(ref mut self)".into()));
            }
            if f.name.0.ends_with(".new")
                && (!matches!(&f.result,Some(t) if t.name.0==*owner&&t.mode==Mode::Owned)
                    || f.params.iter().any(|(n, _)| n.0 == "self"))
            {
                return Err((
                    f.name.1,
                    "constructor must return owned Self without a receiver".into(),
                ));
            }
        }
        if f.name.0 == "c_callback" {
            return Err((f.name.1, "c_callback is a built-in function".into()));
        }
        if f.name.0 == "ptr_offset" {
            return Err((f.name.1, "ptr_offset is a built-in function".into()));
        }
        if f.name.0 == "panic" {
            return Err((f.name.1, "panic is a built-in function".into()));
        }
        if cx.functions.insert(f.name.0.clone(), i).is_some() {
            return Err((f.name.1, format!("duplicate function '{}'", f.name.0)));
        }
        if f.name.0 == "main" && (!f.params.is_empty() || f.result.is_some()) {
            return Err((f.name.1, "MVP entry point must be declare main()".into()));
        }
    }
    if require_main && !cx.functions.contains_key("main") {
        return Err(((0..0).into(), "missing main function".into()));
    }
    // A suite supplies its own native entry point. Keep main callable as a helper.
    let suite = p.functions.iter().any(|f| f.test.is_some());
    let mut functions = vec![];
    let mut checks = vec![];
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
            unsafe_block: false,
            owner: f.owner.as_deref(),
            drops: vec![],
            paths: vec![],
            record: record.clone(),
            cx: &cx,
            locals: HashMap::new(),
            constants: HashMap::new(),
            types: HashMap::new(),
            slots: vec![],
            result,
            output,
            span,
        };
        if functions.is_empty() {
            // Validate before expanding any omitted fields in method bodies.
            for r in &p.records {
                for syntax::Field {
                    name: field,
                    annotation: t,
                    default,
                    ..
                } in &r.fields
                {
                    if let Some(v) = default {
                        if !matches!(
                            v,
                            Expr::Boolean(_)
                                | Expr::Char(_)
                                | Expr::String(_)
                                | Expr::Number(_)
                                | Expr::Decimal(_)
                        ) && !matches!(v,Expr::Unary(Op::Neg,a) if matches!(**a,Expr::Number(_)|Expr::Decimal(_)))
                        {
                            return Err((field.1, "field default must be a literal".into()));
                        }
                        let (ty, m, _) = scope.typed(v, field.1, Ty::parse(&t.name.0))?;
                        if ty != t.name.0 || m != t.mode {
                            return Err((
                                field.1,
                                format!("expected {} for field default", t.name.0),
                            ));
                        }
                    }
                }
            }
        }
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
        // Resolve against the callee's parameter slots, before any body locals.
        // This keeps argument evaluation and ownership transfers single-use.
        let mut preconditions = vec![];
        for (expr, site) in &f.hybrid_conditions {
            let (ty, condition) = scope.scalar(expr, *site)?;
            expect(Ty::Boolean, ty, *site)?;
            let message = modules::compile::failure(&f.name.0);
            preconditions.push(Action::Check(
                condition,
                vec![Action::Panic(Value::String(message))],
                *site,
            ));
        }
        checks.push(preconditions);
        let mut foreign = None;
        let body = if let Some(import) = &f.foreign {
            let symbol = &import.symbol;
            if symbol == "main"
                || symbol.starts_with("parcel_")
                || f.never
                || !f.lifetimes.is_empty()
                || !symbol
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                return Err((span, "invalid C declaration or reserved symbol".into()));
            }
            if import
                .fixed
                .is_some_and(|n| n == 0 || n >= f.params.len() as u128)
            {
                return Err((
                    span,
                    "variadic requires fixed and trailing arguments".into(),
                ));
            }
            let c_type = |t: &Annotation| -> Result<CType> {
                if t.mode == Mode::Owned {
                    if let Some(ty) = Ty::parse(&t.name.0).filter(|t| t.c_abi()) {
                        return Ok(CType::Scalar(ty));
                    }
                    if let Some(r) = p.records.iter().find(|r| r.name.0 == t.name.0)
                        && r.variants.is_empty()
                        && r.destructor.is_none()
                        && !r.fields.is_empty()
                        && !r.name.0.starts_with('$')
                        && r.fields
                            .iter()
                            .all(|field| field.public && field.annotation.mode == Mode::Owned)
                        && let Some(fields) = r
                            .fields
                            .iter()
                            .map(|field| Ty::parse(&field.annotation.name.0).filter(|t| t.c_abi()))
                            .collect::<Option<Vec<_>>>()
                    {
                        return Ok(CType::Struct(fields));
                    }
                }
                Err((t.name.1, "unsupported C ABI type".into()))
            };
            foreign = Some(CImport {
                symbol: symbol.clone(),
                fixed: import.fixed.map(|n| n as usize),
                params: f
                    .params
                    .iter()
                    .map(|(_, t)| c_type(t))
                    .collect::<Result<_>>()?,
                result: f.result.as_ref().map(c_type).transpose()?,
            });
            vec![]
        } else if let Some(action) = heap::intrinsic(f, &cx)? {
            vec![action]
        } else {
            scope.function_body(f)?
        };
        functions.push(Function {
            name: f.name.0.clone(),
            foreign,
            test: f.test.clone(),
            never: f.never,
            main: !suite && f.name.0 == "main",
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
    // Materialize after resolving forward calls and recursion. The original
    // body stays free of checks, even in a program mixing both call kinds.
    let mut entries: Vec<_> = cx.checked.into_inner().into_iter().collect();
    entries.sort_unstable_by_key(|(_, id)| *id);
    for ((source, pending), id) in entries {
        debug_assert_eq!(id, functions.len());
        let mut checked = functions[source].clone();
        checked
            .body
            .splice(0..0, pending.into_iter().map(|i| checks[source][i].clone()));
        functions.push(checked);
    }
    Ok(functions)
}
