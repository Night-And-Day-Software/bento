//! Expressions use block-local registers. Values surviving a control-flow edge
//! reside in slots. Every lexical exit explicitly ends its locals in reverse order.
use crate::ast::{Error, Mode, Op, Span, Ty};
pub use crate::hir::HeapOp;
use crate::hir::{Action, Destructor, Function, Slot, Value};
use std::collections::HashSet;
pub type Reg = usize;
#[derive(Debug)]
pub enum Inst {
    Callback(usize),
    RawLoad(Ty, Reg),
    RawStore(Ty, Reg, Reg),
    Offset(Ty, Reg, Reg),
    Heap(crate::hir::HeapOp, Vec<Ty>),
    InactiveOwner(Ty),
    Format(Ty, crate::ast::Format, Reg),
    JoinStrings(Vec<Reg>),
    Boolean(bool),
    Literal(Ty, u128),
    StringEqual([(Reg, bool); 2]),
    StringData(Reg),
    TakeUtf8(Reg),
    KeyHash(Ty, Reg),
    StringBytes(Reg),
    StringConcat(Reg, Reg),
    Unary(Op, Ty, Reg),
    Cast(Ty, Ty, Reg),
    Binary(Op, Ty, Reg, Reg),
    // Structured short-circuit regions preserve enclosing expression registers.
    Guard(Reg, bool),
    Join(Reg),
    CString(String),
    String(String),
    Load(usize),
    Take(usize),
    Transfer(usize),
    Destroy(Destructor),
    Require(usize),
    Release(usize),
    End(usize),
    Store(usize, Reg),
    Address(usize, Mode),
    Pin(usize, Reg),
    Discard(Reg),
    Clone(Ty, Reg),
    Drop(Reg),

    Call(usize, Vec<Reg>),
    Print(Ty, Reg),
    ReadRef(Reg, Ty),
    Field(Reg, usize),
    ReturnRecord(Vec<Reg>),
    Label(usize),
    Jump(usize),
    Branch(Reg, usize, usize),
    Exit(Option<Reg>),
    Panic(Reg),
    Unreachable,
}
pub struct Body {
    pub name: String,
    pub foreign: Option<crate::hir::CImport>,
    pub test: Option<String>,
    pub main: bool,
    pub params: usize,
    pub slots: Vec<Slot>,
    pub result_ty: Option<Ty>,
    pub record: Vec<Ty>,
    pub modes: Vec<Mode>,
    pub sources: Vec<Vec<usize>>,
    pub code: Vec<Inst>,
    pub result: Option<Reg>,
    pub labels: Vec<usize>,
    pub(crate) spans: Vec<Span>,
    pub(crate) span: Span,
}
#[derive(Clone, Copy)]
struct Loop {
    exit: usize,
    step: usize,
    depth: usize,
}
struct Builder<'a> {
    f: &'a Function,
    code: Vec<Inst>,
    spans: Vec<Span>,
    labels: Vec<usize>,
    active: Vec<usize>,
    fresh: HashSet<usize>,
    result: Option<Reg>,
}
impl Builder<'_> {
    fn emit(&mut self, inst: Inst) -> Reg {
        self.at(inst, self.f.span)
    }
    fn at(&mut self, inst: Inst, s: Span) -> Reg {
        let r = self.code.len();
        self.code.push(inst);
        self.spans.push(s);
        r
    }
    fn label(&mut self) -> usize {
        let l = self.labels.len();
        self.labels.push(usize::MAX);
        l
    }
    fn mark(&mut self, l: usize) {
        self.labels[l] = self.emit(Inst::Label(l));
    }
    fn operands(&mut self, values: &[Value]) -> Vec<Reg> {
        let mut regs = vec![];
        for v in values {
            if let Value::Record(fields) = v {
                let mut evaluated: Vec<_> = fields
                    .iter()
                    .map(|(index, values)| (*index, self.operands(values)))
                    .collect();
                evaluated.sort_by_key(|(i, _)| *i);
                for (_, field) in evaluated {
                    regs.extend(field);
                }
            } else if let Value::RecordCall(i, args, count) = v {
                let base = self.call(*i, args);
                for field in 0..*count {
                    regs.push(self.emit(Inst::Field(base, field)));
                }
            } else {
                regs.push(self.expr(v));
            }
        }
        regs
    }
    fn call(&mut self, i: usize, args: &[Value]) -> Reg {
        let args = self.operands(args);
        self.emit(Inst::Call(i, args))
    }
    fn expr(&mut self, v: &Value) -> Reg {
        match v {
            Value::RawLoad(t, p) => {
                let r = self.expr(p);
                self.emit(Inst::RawLoad(*t, r))
            }
            Value::Offset(t, p, i) => {
                let a = self.expr(p);
                let b = self.expr(i);
                self.emit(Inst::Offset(*t, a, b))
            }
            Value::Transfer(i, s) => self.at(Inst::Transfer(*i), *s),
            Value::Local(i, s) if !self.f.slots[*i].ty.is_owner() => self.at(Inst::Load(*i), *s),
            Value::Local(i, s) | Value::Move(i, s) => self.at(Inst::Take(*i), *s),
            Value::Borrow(i, s, m) => self.at(Inst::Address(*i, *m), *s),
            Value::Clone(i, s) => {
                let r = self.at(Inst::Load(*i), *s);
                self.emit(Inst::Clone(self.f.slots[*i].ty, r))
            }
            Value::InactiveOwner(t) => self.emit(Inst::InactiveOwner(*t)),
            Value::Boolean(b) => self.emit(Inst::Boolean(*b)),
            Value::Format(t, spec, v) => {
                let r = self.expr(v);
                self.emit(Inst::Format(*t, *spec, r))
            }
            Value::JoinStrings(values) => {
                let regs = self.operands(values);
                self.emit(Inst::JoinStrings(regs))
            }
            Value::StringData(a) => {
                let r = self.expr(a);
                self.emit(Inst::StringData(r))
            }
            Value::TakeUtf8(a) => {
                let r = self.expr(a);
                self.emit(Inst::TakeUtf8(r))
            }
            Value::KeyHash(t, a) => {
                let r = self.expr(a);
                self.emit(Inst::KeyHash(*t, r))
            }
            Value::StringBytes(a) => {
                let r = self.expr(a);
                self.emit(Inst::StringBytes(r))
            }
            Value::StringConcat(a, b) => {
                let left = self.expr(a);
                let right = self.expr(b);
                self.emit(Inst::StringConcat(left, right))
            }
            Value::StringEqual(a, b) => {
                let args = [a, b].map(|v| (self.expr(v), matches!(**v, Value::Borrow(..))));
                let result = self.emit(Inst::StringEqual(args));
                for (r, borrowed) in args {
                    if !borrowed {
                        self.emit(Inst::Drop(r));
                    }
                }
                result
            }
            Value::Literal(t, n) => self.emit(Inst::Literal(*t, *n)),
            Value::Callback(i) => self.emit(Inst::Callback(*i)),
            Value::CString(s) => self.emit(Inst::CString(s.clone())),
            Value::String(s) => self.emit(Inst::String(s.clone())),
            Value::Unary(op, t, v) => {
                let r = self.expr(v);
                self.emit(Inst::Unary(*op, *t, r))
            }
            Value::Cast(from, to, v) => {
                let r = self.expr(v);
                self.emit(Inst::Cast(*from, *to, r))
            }
            Value::Binary(op, t, a, b) => {
                let a = self.expr(a);
                if matches!(op, Op::And | Op::Or) {
                    self.emit(Inst::Guard(a, *op == Op::Or));
                    let b = self.expr(b);
                    self.emit(Inst::Join(b))
                } else {
                    let b = self.expr(b);
                    self.emit(Inst::Binary(*op, *t, a, b))
                }
            }
            Value::Record(_) | Value::RecordCall(..) => {
                unreachable!("record used in scalar position")
            }
            Value::Call(i, args) => self.call(*i, args),
        }
    }
    fn cleanup(&mut self, depth: usize) {
        for k in (depth..self.active.len()).rev() {
            let id = self.active[k];
            if id >= self.f.params || self.f.slots[id].mode == Mode::Owned {
                for &d in &self.f.drops {
                    if d.start + d.len == id + 1 && self.f.slots[d.start].mode == Mode::Owned {
                        self.emit(Inst::Destroy(d));
                    }
                }
                self.emit(Inst::End(id));
            }
        }
    }
    fn block(&mut self, body: &[Action], cycle: Option<Loop>, root: bool) -> Result<bool, Error> {
        let depth = if root { 0 } else { self.active.len() };
        let mut terminated = false;
        for action in body {
            if terminated {
                return Err((self.f.span, "unreachable statement".into()));
            }
            match action {
                Action::RawStore(t, p, v) => {
                    let a = self.expr(p);
                    let b = self.expr(v);
                    self.emit(Inst::RawStore(*t, a, b));
                }
                Action::Heap(op, layout) => {
                    self.emit(Inst::Heap(*op, layout.clone()));
                    terminated = true;
                }
                Action::Panic(message) => {
                    let r = self.expr(message);
                    self.emit(Inst::Panic(r));
                    self.emit(Inst::Unreachable);
                    terminated = true;
                }
                Action::Check(condition, handler, s) => {
                    let pass = self.label();
                    let fail = self.label();
                    let test = self.expr(condition);
                    self.at(Inst::Branch(test, pass, fail), *s);
                    self.mark(fail);
                    if !self.block(handler, None, false)? {
                        return Err((*s, "incorrect block must terminate the function".into()));
                    }
                    self.mark(pass);
                }
                Action::Declare(ids, initialized) => {
                    self.active.extend(ids);
                    if *initialized {
                        self.fresh.extend(ids);
                    }
                }
                Action::Set(ids, values, s)
                | Action::Replace(ids, values, s, ..)
                | Action::Temporary(ids, values, s)
                | Action::Pin(ids, values, s) => {
                    let depth = self.active.len();
                    if matches!(action, Action::Temporary(..)) {
                        self.active.extend(ids);
                        self.fresh.extend(ids);
                    }

                    let regs = self.operands(values);
                    assert_eq!(regs.len(), ids.len());
                    if let Action::Replace(_, _, _, _, drops, required) = action {
                        for &i in required {
                            self.at(Inst::Require(i), *s);
                        }
                        // Match scope exit order, including enclosing destructors
                        // before any of their nested fields are overwritten.
                        for &i in ids.iter().rev() {
                            for &d in drops {
                                if d.start + d.len == i + 1 {
                                    self.at(Inst::Destroy(d), *s);
                                }
                            }
                        }
                    }
                    for (&i, r) in ids.iter().zip(regs).rev() {
                        let slot = &self.f.slots[i];
                        let first = self.fresh.remove(&i);
                        if (first && slot.mode != Mode::Owned)
                            || matches!(action, Action::Pin(..))
                            || matches!(action,Action::Replace(_,_,_,pins,..) if pins.contains(&i))
                        {
                            self.at(Inst::Pin(i, r), *s);
                        } else {
                            if !first && slot.ty.is_owner() {
                                self.at(Inst::Release(i), *s);
                            }
                            self.at(Inst::Store(i, r), *s);
                        }
                    }
                    if matches!(action, Action::Temporary(..)) {
                        self.cleanup(depth);
                        self.active.truncate(depth);
                    }
                }
                Action::PrintReference(t, v) => {
                    let r = self.expr(v);
                    let value = self.emit(Inst::ReadRef(r, *t));
                    self.emit(Inst::Print(*t, value));
                }
                Action::ReturnRecord(values) => {
                    let fields = self.operands(values);
                    self.cleanup(0);
                    self.emit(Inst::ReturnRecord(fields));
                    terminated = true;
                }
                Action::Print(t, v) => {
                    let r = if let Value::Local(i, s) = v {
                        self.at(Inst::Load(*i), *s)
                    } else {
                        self.expr(v)
                    };
                    self.emit(Inst::Print(*t, r));
                    if *t == Ty::String && !matches!(v, Value::Local(..)) {
                        self.emit(Inst::Drop(r));
                    }
                }
                Action::Diverge(i, args) => {
                    self.call(*i, args);
                    self.emit(Inst::Unreachable);
                    terminated = true;
                }
                Action::Call(i, args, t, m) => {
                    let r = self.call(*i, args);
                    if *m != Mode::Owned {
                        self.emit(Inst::Discard(r));
                    } else if *t == Some(Ty::String) {
                        self.emit(Inst::Drop(r));
                    } else if t.is_some() {
                        self.emit(Inst::Discard(r));
                    }
                }
                Action::Return(v, s) => {
                    if self.f.never {
                        return Err((*s, "never function cannot return".into()));
                    }
                    let r = v.as_ref().map(|v| self.expr(v));
                    self.cleanup(0);
                    if root {
                        self.result = r;
                    } else {
                        self.at(Inst::Exit(r), *s);
                    }
                    terminated = true;
                }
                Action::Block(b) => terminated = self.block(b, cycle, false)?,
                Action::If(c, t, e) => {
                    let (yes, no, join) = (self.label(), self.label(), self.label());
                    let r = self.expr(c);
                    self.emit(Inst::Branch(r, yes, no));
                    self.mark(yes);
                    let left = self.block(t, cycle, false)?;
                    if !left {
                        self.emit(Inst::Jump(join));
                    }
                    self.mark(no);
                    let right = self.block(e, cycle, false)?;
                    if !right {
                        self.emit(Inst::Jump(join));
                    }
                    terminated = left && right;
                    if !terminated {
                        self.mark(join);
                    }
                }
                Action::Loop(cond, body, range) => {
                    let (head, start, exit) = (self.label(), self.label(), self.label());
                    let step = if range.is_some() { self.label() } else { head };
                    self.emit(Inst::Jump(head));
                    self.mark(head);
                    if let Some(c) = cond {
                        let r = self.expr(c);
                        self.emit(Inst::Branch(r, start, exit));
                    } else {
                        self.emit(Inst::Jump(start));
                    }
                    self.mark(start);
                    let inner = Loop {
                        exit,
                        step,
                        depth: self.active.len(),
                    };
                    let from = self.code.len();
                    if !self.block(body, Some(inner), false)? {
                        self.emit(Inst::Jump(step));
                    }
                    if let Some((i, limit, inclusive)) = range
                        && self.code[from..]
                            .iter()
                            .any(|x| matches!(x,Inst::Jump(l) if *l==step))
                    {
                        self.mark(step);
                        let ty = self.f.slots[*i].ty;
                        if *inclusive {
                            let a = self.emit(Inst::Load(*i));
                            let b = self.emit(Inst::Load(*limit));
                            let last = self.emit(Inst::Binary(Op::Eq, ty, a, b));
                            let inc = self.label();
                            self.emit(Inst::Branch(last, exit, inc));
                            self.mark(inc);
                        }
                        let a = self.emit(Inst::Load(*i));
                        let one = self.emit(Inst::Literal(ty, 1));
                        let next = self.emit(Inst::Binary(Op::Add, ty, a, one));
                        self.emit(Inst::Store(*i, next));
                        self.emit(Inst::Jump(head));
                    }
                    terminated = cond.is_none()
                        && !self.code[from..]
                            .iter()
                            .any(|x| matches!(x,Inst::Jump(l) if *l==exit));
                    if !terminated {
                        self.mark(exit);
                    }
                }
                Action::Jump(br, s) => {
                    let l = cycle.ok_or((*s, "break or continue outside loop".into()))?;
                    self.cleanup(l.depth);
                    self.emit(Inst::Jump(if *br { l.exit } else { l.step }));
                    terminated = true;
                }
            }
        }
        if !terminated {
            self.cleanup(depth);
        }
        self.active.truncate(depth);
        Ok(terminated)
    }
}
fn lower(f: Function) -> Result<Body, Error> {
    let mut b = Builder {
        f: &f,
        code: vec![],
        spans: vec![],
        labels: vec![],
        active: (0..f.params).collect(),
        fresh: HashSet::new(),
        result: None,
    };
    let terminated = b.block(&f.body, None, true)?;
    if !terminated && f.never {
        return Err((f.span, "never function may return".into()));
    }
    if f.foreign.is_none() && !terminated && (f.result.is_some() || !f.record.is_empty()) {
        return Err((f.span, "missing return value".into()));
    }
    Ok(Body {
        main: f.main,
        params: f.params,
        code: b.code,
        spans: b.spans,
        labels: b.labels,
        result: b.result,
        name: f.name,
        foreign: f.foreign,
        span: f.span,
        slots: f.slots,
        test: f.test,
        result_ty: f.result,
        record: f.record,
        modes: f.modes,
        sources: f.sources,
    })
}

mod verify;
pub struct Program(Vec<Body>);
impl Program {
    pub fn bodies(&self) -> &[Body] {
        &self.0
    }
}
pub fn check(functions: Vec<Function>) -> Result<Program, Error> {
    let bodies = functions
        .into_iter()
        .map(lower)
        .collect::<Result<Vec<_>, _>>()?;
    verify::program(&bodies)?;
    Ok(Program(bodies))
}
