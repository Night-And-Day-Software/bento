//! Forward dataflow over MIR basic blocks. A read needs definite initialization.
//! Cleanup needs possible initialization, and uses a null pointer as a drop flag.
//! A backward pass determines which reference bindings remain in use.
use super::{Body, Error, Inst, Mode, Op, Reg, Ty};
use anyhow::{Context, Result, bail, ensure};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Loan {
    mode: Mode,
    ty: Ty,
    parents: Vec<usize>,
    roots: Vec<usize>,
}
impl Loan {
    fn union(&mut self, other: &Loan) -> bool {
        let before = (self.parents.len(), self.roots.len());
        self.parents.extend(&other.parents);
        self.parents.sort_unstable();
        self.parents.dedup();
        self.roots.extend(&other.roots);
        self.roots.sort_unstable();
        self.roots.dedup();
        before != (self.parents.len(), self.roots.len())
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Register {
    Value(Ty),
    View(Ty),
    Address(Loan),
    Record(Vec<Option<Register>>),
}
#[derive(Clone, Default, PartialEq, Eq)]
struct State {
    live: bool,
    maybe: bool,
    written: bool,
    loan: Option<Loan>,
}
impl State {
    fn init(&mut self) {
        self.live = true;
        self.maybe = true;
        self.written = true;
    }
    fn clear(&mut self) {
        self.live = false;
        self.maybe = false;
    }
}
type Regs = HashMap<Reg, Register>;
fn consume(regs: &mut Regs, r: Reg, t: Ty) -> Result<()> {
    ensure!(
        regs.remove(&r) == Some(Register::Value(t)),
        "expected owned {t:?} in r{r}"
    );
    Ok(())
}
fn address(regs: &mut Regs, r: Reg) -> Result<Loan> {
    let Some(Register::Address(l)) = regs.remove(&r) else {
        bail!("expected reference")
    };
    Ok(l)
}
// Each Pin kills the preceding definition, including on back edges.
fn reference_uses(f: &Body) -> Result<Vec<HashSet<usize>>> {
    let mut live = vec![HashSet::new(); f.code.len() + 1];
    if !f.code.iter().any(|inst| matches!(inst, Inst::Pin(..))) {
        return Ok(live);
    }
    let target = |l: usize| {
        f.labels
            .get(l)
            .copied()
            .filter(|&idx| idx < f.code.len())
            .context("invalid label")
    };
    loop {
        let mut changed = false;
        for (pc, inst) in f.code.iter().enumerate().rev() {
            let mut next = match *inst {
                Inst::Jump(l) => live[target(l)?].clone(),
                Inst::Branch(_, a, b) => {
                    live[target(a)?].union(&live[target(b)?]).copied().collect()
                }
                Inst::Unreachable | Inst::Exit(_) | Inst::ReturnRecord(_) => HashSet::new(),
                _ => live[pc + 1].clone(),
            };
            match *inst {
                Inst::Pin(i, _) | Inst::End(i) => {
                    next.remove(&i);
                }
                Inst::Transfer(i)
                | Inst::Address(i, _)
                | Inst::Store(i, _)
                | Inst::Release(i)
                | Inst::Load(i)
                | Inst::Take(i)
                    if i >= f.params && f.slots.get(i).is_some_and(|s| s.mode != Mode::Owned) =>
                {
                    next.insert(i);
                }
                _ => (),
            }
            if live[pc] != next {
                live[pc] = next;
                changed = true;
            }
        }
        if !changed {
            return Ok(live);
        }
    }
}
fn check_free(
    live: &HashSet<usize>,
    slots: &[State],
    regs: &Regs,
    i: usize,
    mode: Mode,
    name: &str,
) -> Result<()> {
    let loans =
        live.iter()
            .filter_map(|&i| slots[i].loan.as_ref())
            .chain(regs.values().filter_map(|r| {
                if let Register::Address(l) = r {
                    Some(l)
                } else {
                    None
                }
            }));
    for loan in loans {
        if loan.parents.contains(&i) && (mode != Mode::Shared || loan.mode != Mode::Shared) {
            let reason = if mode == Mode::Owned {
                "move from borrowed slot"
            } else {
                "invalid loan or write"
            };
            bail!("conflicting access to borrowed binding '{name}': {reason}");
        }
    }
    Ok(())
}
fn transfer_result(f: &Body, regs: &mut Regs, r: Reg, t: Ty, index: usize) -> Result<()> {
    if f.modes[index] == Mode::Owned {
        return consume(regs, r, t);
    }
    let loan = address(regs, r)?;
    ensure!(
        loan.ty == t && loan.mode == f.modes[index],
        "reference return mismatch"
    );
    ensure!(
        !loan.roots.is_empty() && loan.roots.iter().all(|i| f.sources[index].contains(i)),
        "returned reference violates input lifetime or refers to a local"
    );
    Ok(())
}
fn finish(f: &Body, slots: &[State], regs: &mut Regs, result: Option<Reg>) -> Result<()> {
    match (f.result_ty, result) {
        (Some(t), Some(r)) => transfer_result(f, regs, r, t, 0)?,
        (None, None) => (),
        _ => bail!("return type mismatch"),
    }
    for (i, (slot, state)) in f.slots.iter().zip(slots).enumerate() {
        if i < f.params && slot.mode != Mode::Owned {
            ensure!(state.live || slot.embedded, "borrowed slot emptied");
        } else if slot.ty.is_owner() || slot.mode != Mode::Owned {
            ensure!(!state.maybe, "owner leaked or loan not ended");
        }
    }
    ensure!(regs.is_empty(), "unconsumed owner or loan");
    Ok(())
}
fn merge(
    incoming: &mut HashMap<usize, Vec<State>>,
    pending: &mut VecDeque<usize>,
    dest: usize,
    slots: &[State],
) -> Result<()> {
    if let Some(old) = incoming.get_mut(&dest) {
        let mut changed = false;
        for (a, b) in old.iter_mut().zip(slots) {
            if let Some(other) = &b.loan {
                if let Some(current) = &mut a.loan {
                    changed |= current.union(other);
                } else {
                    a.loan = Some(other.clone());
                    changed = true;
                }
            }
            let next = (a.live && b.live, a.maybe || b.maybe, a.written || b.written);
            changed |= next != (a.live, a.maybe, a.written);
            (a.live, a.maybe, a.written) = next;
        }
        if !changed {
            return Ok(());
        }
    } else {
        incoming.insert(dest, slots.to_vec());
    }
    pending.push_back(dest);
    Ok(())
}

fn body(f: &Body, functions: &[Body], at: &mut usize) -> Result<()> {
    use Register::*;
    ensure!(f.params <= f.slots.len(), "invalid parameter count");
    let uses = reference_uses(f)?;
    let mut initial = vec![State::default(); f.slots.len()];
    for state in &mut initial[..f.params] {
        state.init();
    }
    let mut incoming = HashMap::from([(0, initial)]);
    let mut pending = VecDeque::from([0]);
    while let Some(start) = pending.pop_front() {
        let mut slots = incoming[&start].clone();
        let mut regs = Regs::new();
        let mut guards = Vec::new();
        let mut pc = start;
        loop {
            *at = pc;
            let Some(inst) = f.code.get(pc) else {
                ensure!(guards.is_empty(), "unterminated guard");
                ensure!(f.record.is_empty(), "missing record return");
                finish(f, &slots, &mut regs, f.result)?;
                break;
            };
            ensure!(
                guards.is_empty()
                    || !matches!(
                        inst,
                        Inst::Unreachable
                            | Inst::Jump(_)
                            | Inst::Branch(..)
                            | Inst::Exit(_)
                            | Inst::ReturnRecord(_)
                            | Inst::Store(..)
                            | Inst::Pin(..)
                            | Inst::End(_)
                            | Inst::Release(_)
                            | Inst::Destroy(_)
                    ),
                "invalid short circuit region"
            );
            let mut out = None;
            match *inst {
                Inst::Label(_) => ensure!(start == pc, "fallthrough into label"),
                Inst::Jump(l) | Inst::Branch(_, l, _) => {
                    let mut targets = vec![l];
                    if let Inst::Branch(r, _, other) = *inst {
                        consume(&mut regs, r, Ty::Boolean)?;
                        targets.push(other);
                    }
                    ensure!(regs.is_empty(), "live register at control-flow edge");
                    for target in targets {
                        let dest = *f.labels.get(target).context("missing label")?;
                        ensure!(
                            matches!(f.code.get(dest),Some(Inst::Label(i)) if *i==target),
                            "invalid label"
                        );
                        merge(&mut incoming, &mut pending, dest, &slots)?;
                    }
                    break;
                }
                Inst::Panic(r) => {
                    consume(&mut regs, r, Ty::String)?;
                    ensure!(
                        matches!(f.code.get(pc + 1), Some(Inst::Unreachable)),
                        "panic must terminate"
                    );
                }
                Inst::Unreachable => break,
                Inst::Exit(r) => {
                    ensure!(guards.is_empty(), "unterminated guard");
                    ensure!(f.record.is_empty(), "missing record return");
                    finish(f, &slots, &mut regs, r)?;
                    break;
                }
                Inst::Boolean(_) => out = Some(Value(Ty::Boolean)),
                Inst::Literal(t, _) => {
                    ensure!(t.numeric() || t == Ty::Char, "invalid literal");
                    out = Some(Value(t))
                }
                Inst::Format(t, spec, r) => {
                    ensure!(spec.accepts(t), "invalid scalar format");
                    consume(&mut regs, r, t)?;
                    out = Some(Value(Ty::String));
                }
                Inst::JoinStrings(ref values) => {
                    for &r in values {
                        consume(&mut regs, r, Ty::String)?;
                    }
                    out = Some(Value(Ty::String));
                }
                Inst::TakeUtf8(a) => {
                    consume(&mut regs, a, Ty::parse("*mut u8").unwrap())?;
                    out = Some(Value(Ty::String));
                }
                Inst::KeyHash(t, a) => {
                    let loan = address(&mut regs, a)?;
                    ensure!(
                        loan.mode == Mode::Shared && loan.ty == t && t != Ty::Heap,
                        "invalid key loan"
                    );
                    out = Some(Value(Ty::Int));
                }
                Inst::StringData(a) | Inst::StringBytes(a) | Inst::StringConcat(a, _) => {
                    let check = |loan: Loan| -> Result<()> {
                        ensure!(
                            loan.ty == Ty::String && loan.mode == Mode::Shared,
                            "expected shared string loan"
                        );
                        Ok(())
                    };
                    check(address(&mut regs, a)?)?;
                    out = Some(Value(if let Inst::StringConcat(_, b) = inst {
                        check(address(&mut regs, *b)?)?;
                        Ty::String
                    } else if matches!(inst, Inst::StringData(_)) {
                        Ty::parse("cstr").unwrap()
                    } else {
                        Ty::Int
                    }));
                }
                Inst::StringEqual(args) => {
                    for (r, borrowed) in args {
                        if borrowed {
                            ensure!(
                                address(&mut regs, r)?.ty == Ty::String,
                                "expected string loan"
                            );
                        } else {
                            ensure!(
                                regs.get(&r) == Some(&Value(Ty::String)),
                                "expected string owner"
                            );
                        }
                    }
                    out = Some(Value(Ty::Boolean))
                }
                Inst::Heap(op, ref layout) => {
                    ensure!(
                        pc == 0 && f.code.len() == 1 && f.params == f.slots.len(),
                        "invalid heap method"
                    );
                    ensure!(
                        op.valid(layout, &f.slots, f.result_ty, &f.record, &f.modes)
                            && f.sources.len() == f.modes.len()
                            && f.sources.iter().zip(&f.modes).all(|(sources, mode)| {
                                if *mode == Mode::Owned {
                                    sources.is_empty()
                                } else {
                                    sources == &[0]
                                }
                            }),
                        "invalid heap signature"
                    );
                    break;
                }
                Inst::InactiveOwner(t) => {
                    ensure!(t.is_owner(), "invalid inactive owner");
                    out = Some(Value(t));
                }
                Inst::Callback(i) => {
                    let target = functions.get(i).context("unknown callback")?;
                    ensure!(
                        !target.main
                            && target.test.is_none()
                            && target.foreign.is_none()
                            && target.record.is_empty()
                            && target.result_ty.is_none_or(Ty::c_abi)
                            && target.modes.iter().all(|m| *m == Mode::Owned)
                            && target
                                .slots
                                .iter()
                                .take(target.params)
                                .all(|p| p.mode == Mode::Owned && p.ty.c_abi()),
                        "invalid C callback"
                    );
                    out = Some(Value(Ty::Usize));
                }
                Inst::CString(_) => out = Some(Value(Ty::parse("cstr").unwrap())),
                Inst::RawLoad(t, a) | Inst::RawStore(t, a, _) | Inst::Offset(t, a, _) => {
                    let Ty::Ptr(p) = t else {
                        bail!("expected raw pointer")
                    };
                    consume(&mut regs, a, t)?;
                    match f.code[pc] {
                        Inst::RawStore(_, _, r) => {
                            ensure!(p.mutable, "write through const pointer");
                            consume(&mut regs, r, p.element)?
                        }
                        Inst::Offset(_, _, r) => {
                            consume(&mut regs, r, Ty::Usize)?;
                            out = Some(Value(t))
                        }
                        _ => out = Some(Value(p.element)),
                    }
                }
                Inst::String(_) => out = Some(Value(Ty::String)),
                Inst::Load(i) | Inst::Take(i) | Inst::Address(i, _) => {
                    let slot = f.slots.get(i).context("unknown slot")?;
                    let state = &slots[i];
                    ensure!(
                        state.live,
                        "use of {} binding '{}' (dead slot)",
                        if state.written {
                            "moved"
                        } else {
                            "uninitialized"
                        },
                        slot.name
                    );
                    let mode = match inst {
                        Inst::Take(_) => Mode::Owned,
                        Inst::Address(_, m) => *m,
                        _ => Mode::Shared,
                    };
                    check_free(&uses[pc], &slots, &regs, i, mode, &slot.name)?;
                    match *inst {
                        Inst::Load(_) => {
                            if slot.ty.is_owner() {
                                ensure!(
                                    matches!(f.code.get(pc+1),Some(Inst::Print(Ty::String,r)|Inst::Clone(_,r)) if *r==pc),
                                    "escaping string view"
                                );
                                out = Some(View(slot.ty));
                            } else {
                                out = Some(Value(slot.ty));
                            }
                        }
                        Inst::Take(_) => {
                            ensure!(
                                slot.mode == Mode::Owned,
                                "cannot move out of borrowed binding '{}'",
                                slot.name
                            );
                            slots[i].clear();
                            out = Some(Value(slot.ty));
                        }
                        Inst::Address(_, m) => {
                            ensure!(
                                m == Mode::Shared || (m == Mode::Exclusive && slot.mutable),
                                "invalid loan"
                            );
                            let roots = state
                                .loan
                                .as_ref()
                                .map_or_else(|| vec![i], |l| l.roots.clone());
                            let mut parents = vec![i];
                            if let Some(parent) = &state.loan {
                                parents.extend_from_slice(&parent.parents);
                            }
                            out = Some(Address(Loan {
                                mode: m,
                                ty: slot.ty,
                                parents,
                                roots,
                            }));
                        }
                        _ => unreachable!(),
                    }
                }
                Inst::Require(i) => ensure!(
                    slots.get(i).is_some_and(|s| s.live),
                    "class must be initialized before field assignment"
                ),
                Inst::Destroy(d) => {
                    let callee = functions.get(d.function).context("unknown destructor")?;
                    ensure!(
                        callee.params == d.len && d.len > 0 && d.start + d.len <= slots.len(),
                        "invalid destructor layout"
                    );
                    for (i, param) in (d.start..d.start + d.len).zip(&callee.slots) {
                        let slot = &f.slots[i];
                        ensure!(
                            (slot.mode == Mode::Owned
                                || (slot.mode == Mode::Exclusive && slots[i].live))
                                && param.mode == Mode::Exclusive
                                && slot.ty == param.ty
                                && slots[i].maybe == slots[d.start].maybe
                                && slots[i].live == slots[d.start].live,
                            "incomplete class at destruction"
                        );
                        check_free(&uses[pc], &slots, &regs, i, Mode::Exclusive, &slot.name)?;
                    }
                }
                Inst::Transfer(i) => {
                    let slot = f.slots.get(i).context("unknown field")?;
                    ensure!(
                        slot.embedded && slot.mode != Mode::Owned,
                        "cannot move out of borrowed binding"
                    );
                    ensure!(slots[i].live, "use of moved binding '{}'", slot.name);
                    check_free(&uses[pc], &slots, &regs, i, Mode::Owned, &slot.name)?;
                    slots[i].clear();
                    out = Some(Address(slots[i].loan.take().unwrap_or(Loan {
                        ty: slot.ty,
                        mode: slot.mode,
                        parents: vec![i],
                        roots: vec![i],
                    })));
                }
                Inst::Pin(i, r) => {
                    let slot = f.slots.get(i).context("unknown alias")?;
                    let loan = address(&mut regs, r)?;
                    ensure!(
                        (!slots[i].written || slot.rebind)
                            && slot.mode == loan.mode
                            && slot.ty == loan.ty,
                        "invalid reference binding or immutable binding"
                    );
                    // Children still protect the old referent via their own roots.
                    // This slot now denotes a different definition.
                    for state in &mut slots {
                        if let Some(l) = &mut state.loan {
                            l.parents.retain(|&p| p != i);
                        }
                    }
                    let mut loan = loan;
                    loan.parents.retain(|&p| p != i);
                    slots[i].init();
                    slots[i].loan = Some(loan);
                }
                Inst::End(i) => {
                    let slot = f.slots.get(i).context("unknown local")?;
                    if slot.mode == Mode::Owned {
                        check_free(&uses[pc], &slots, &regs, i, Mode::Owned, &slot.name)?;
                    }
                    slots[i] = State::default();
                }
                Inst::Release(i) | Inst::Store(i, _) => {
                    let slot = f.slots.get(i).context("unknown slot")?;
                    check_free(&uses[pc], &slots, &regs, i, Mode::Exclusive, &slot.name)?;
                    let state = &mut slots[i];
                    if slot.mode != Mode::Owned {
                        ensure!(
                            slot.mode == Mode::Exclusive,
                            "invalid release or write of immutable binding '{}'",
                            slot.name
                        );
                        ensure!(
                            state.live
                                || matches!(inst, Inst::Store(..))
                                    && slot.ty.is_owner()
                                    && pc > 0
                                    && matches!(f.code[pc-1],Inst::Release(j) if j==i),
                            "use of moved reference"
                        );
                    }
                    if matches!(inst, Inst::Release(_)) {
                        ensure!(
                            slot.ty.is_owner() && slot.mode != Mode::Shared,
                            "invalid release of immutable binding '{}'",
                            slot.name
                        );
                        ensure!(
                            matches!(f.code.get(pc+1),Some(Inst::Store(j,_)) if *j==i),
                            "dead slot or borrowed owner must be replaced immediately"
                        );
                        state.clear();
                    } else if let Inst::Store(_, r) = *inst {
                        ensure!(
                            !slot.ty.is_owner() || !state.maybe,
                            "overwriting live owner"
                        );
                        ensure!(
                            slot.mutable || !state.written,
                            "cannot assign to immutable binding '{}'",
                            slot.name
                        );
                        consume(&mut regs, r, slot.ty)?;
                        state.init();
                    }
                }
                Inst::Call(index, ref args) => {
                    let callee = functions.get(index).context("unknown function")?;
                    ensure!(args.len() == callee.params, "argument count mismatch");
                    let mut loans = vec![None; callee.params];
                    for (i, (&r, param)) in args.iter().zip(&callee.slots).enumerate() {
                        if param.mode == Mode::Owned {
                            consume(&mut regs, r, param.ty)?;
                        } else {
                            let loan = address(&mut regs, r)?;
                            ensure!(
                                loan.mode == param.mode && loan.ty == param.ty,
                                "reference mismatch"
                            );
                            loans[i] = Some(loan);
                        }
                    }
                    let returned = |index: usize, ty| {
                        let mode = callee.modes[index];
                        if mode == Mode::Owned {
                            return Value(ty);
                        }
                        let mut result = Loan {
                            ty,
                            mode,
                            parents: vec![],
                            roots: vec![],
                        };
                        for &source in &callee.sources[index] {
                            if let Some(loan) = &loans[source] {
                                result.union(loan);
                            }
                        }
                        Address(result)
                    };
                    if !callee.record.is_empty() {
                        out = Some(Record(
                            callee
                                .record
                                .iter()
                                .enumerate()
                                .map(|(i, &ty)| Some(returned(i, ty)))
                                .collect(),
                        ));
                    } else {
                        out = callee.result_ty.map(|ty| returned(0, ty));
                    }
                }
                Inst::ReadRef(r, t) => {
                    let loan = address(&mut regs, r)?;
                    ensure!(loan.ty == t, "reference type mismatch");
                    if loan.ty.is_owner() {
                        ensure!(
                            matches!(f.code.get(pc+1),Some(Inst::Print(Ty::String,x)) if *x==pc),
                            "escaping reference view"
                        );
                        out = Some(View(loan.ty));
                    } else {
                        out = Some(Value(loan.ty));
                    }
                }
                Inst::Field(base, index) => {
                    let Some(Record(fields)) = regs.get_mut(&base) else {
                        bail!("expected record")
                    };
                    let ty = fields
                        .get_mut(index)
                        .and_then(Option::take)
                        .context("field already taken or out of bounds")?;
                    out = Some(ty);
                    if fields.iter().all(Option::is_none) {
                        regs.remove(&base);
                    }
                }
                Inst::ReturnRecord(ref fields) => {
                    ensure!(
                        !f.record.is_empty() && fields.len() == f.record.len(),
                        "record result mismatch"
                    );
                    for (index, (&r, &ty)) in fields.iter().zip(&f.record).enumerate() {
                        transfer_result(f, &mut regs, r, ty, index)?;
                    }
                    finish(f, &slots, &mut regs, None)?;
                    break;
                }
                Inst::Discard(r) => match regs.remove(&r) {
                    Some(Address(_)) => (),
                    Some(Value(t)) if !t.is_owner() => (),
                    _ => bail!("cannot discard owner"),
                },
                Inst::Guard(r, _) => {
                    consume(&mut regs, r, Ty::Boolean)?;
                    guards.push((regs.clone(), slots.clone()));
                }
                Inst::Join(r) => {
                    consume(&mut regs, r, Ty::Boolean)?;
                    let (outer, before) = guards.pop().context("missing guard")?;
                    ensure!(outer == regs, "short circuit changed enclosing registers");
                    // Expressions may move values but cannot initialize slots.
                    for (slot, old) in slots.iter_mut().zip(before) {
                        slot.live &= old.live;
                        slot.maybe |= old.maybe;
                    }
                    out = Some(Value(Ty::Boolean));
                }
                Inst::Unary(op, t, r) => {
                    ensure!(
                        matches!(op, Op::Neg | Op::Not | Op::Invert) && op.accepts(t),
                        "invalid unary operator"
                    );
                    consume(&mut regs, r, t)?;
                    out = Some(Value(t));
                }
                Inst::Cast(from, to, r) => {
                    ensure!(from.can_cast(to), "invalid cast");
                    consume(&mut regs, r, from)?;
                    out = Some(Value(to));
                }
                Inst::Binary(op, t, a, b) => {
                    ensure!(
                        !matches!(op, Op::Neg | Op::Not | Op::Invert | Op::And | Op::Or)
                            && op.accepts(t),
                        "invalid binary operator"
                    );
                    consume(&mut regs, a, t)?;
                    consume(&mut regs, b, t)?;
                    out = Some(Value(if op.comparison() { Ty::Boolean } else { t }));
                }
                Inst::Clone(ty, r) => {
                    ensure!(regs.remove(&r) == Some(View(ty)), "invalid clone");
                    out = Some(Value(ty));
                }
                Inst::Print(ty, r) => {
                    if ty == Ty::String && regs.get(&r) == Some(&View(Ty::String)) {
                        regs.remove(&r);
                    } else if ty != Ty::String {
                        consume(&mut regs, r, ty)?;
                    } else {
                        ensure!(regs.get(&r) == Some(&Value(ty)), "invalid print");
                    }
                }
                Inst::Drop(r) => consume(&mut regs, r, Ty::String)?,
            }
            if let Some(v) = out {
                regs.insert(pc, v);
            }
            pc += 1;
        }
    }
    Ok(())
}
pub(super) fn program(functions: &[Body]) -> std::result::Result<(), Error> {
    for f in functions {
        if f.foreign.is_some() {
            continue;
        }
        let mut at = 0;
        body(f, functions, &mut at)
            .map_err(|e| (f.spans.get(at).copied().unwrap_or(f.span), e.to_string()))?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use {crate::hir, crate::mir, crate::parser as syntax};

    fn corrupt(source: &str, edit: impl FnOnce(&mut Body), expected: &str) {
        let ast = syntax::parse(source).unwrap();
        let mut bodies = mir::check(hir::resolve(&ast).unwrap()).unwrap().0;
        edit(&mut bodies[0]);
        let err = program(&bodies).unwrap_err().1;
        assert!(format!("{err:#}").contains(expected), "{err:#}");
    }

    #[test]
    fn heap_borrow_must_protect_its_receiver() {
        let ast = syntax::parse("declare main() { const b=Box.new(1) }").unwrap();
        let mut bodies = mir::check(hir::resolve(&ast).unwrap()).unwrap().0;
        let borrow = bodies
            .iter_mut()
            .find(|f| {
                matches!(
                    f.code.first(),
                    Some(Inst::Heap(mir::HeapOp::Get(_, Mode::Shared), _))
                )
            })
            .unwrap();
        borrow.sources[0].clear();
        assert!(
            program(&bodies)
                .unwrap_err()
                .1
                .contains("invalid heap signature")
        );
    }

    #[test]
    fn malformed_transfers_and_destruction() {
        corrupt(
            "declare main() { var x = 0 }",
            |f| f.code.insert(2, Inst::Transfer(0)),
            "cannot move out",
        );
        corrupt(
            "declare main() { var x = 0; const p = ref x }",
            |f| {
                f.code.insert(4, Inst::Address(0, Mode::Shared));
                f.code.insert(5, Inst::Pin(1, 4));
            },
            "immutable binding",
        );
        corrupt(
            "declare main() { const c = C { n:1 } }\ndeclare class C { pub n:int; declare drop(self:ref mut Self) {} }",
            |f| {
                for inst in &mut f.code {
                    if let Inst::Destroy(d) = inst {
                        d.len += 1;
                    }
                }
            },
            "invalid destructor layout",
        );
    }

    #[test]
    fn missing_duplicate_and_premature_releases() {
        let src = r#"declare main() { var s = "one" }"#;
        corrupt(
            src,
            |f| {
                f.code.pop();
            },
            "owner leaked",
        );
        corrupt(src, |f| f.code.push(Inst::Release(0)), "dead slot");
        corrupt(src, |f| f.code.insert(2, Inst::Drop(0)), "expected owned");
        corrupt(
            src,
            |f| f.code.insert(2, Inst::Store(0, 0)),
            "overwriting live owner",
        );
        corrupt(src, |f| f.code.push(Inst::Take(0)), "dead slot");
    }

    #[test]
    fn loan_conflicts_and_escapes() {
        let src = r#"declare main() { var s = "one" }"#;
        corrupt(
            src,
            |f| {
                f.code.insert(2, Inst::Address(0, Mode::Shared));
                f.code.insert(3, Inst::Address(0, Mode::Exclusive));
            },
            "invalid loan",
        );
        corrupt(
            src,
            |f| {
                f.code.insert(2, Inst::Address(0, Mode::Shared));
                f.code.insert(3, Inst::Take(0));
            },
            "move from borrowed",
        );
        corrupt(
            src,
            |f| f.code.insert(2, Inst::Load(0)),
            "escaping string view",
        );
        corrupt(
            "declare f(x:ref string) {}\ndeclare main() {}",
            |f| f.code.push(Inst::Release(0)),
            "invalid release",
        );
        corrupt(
            "declare f(x:ref mut string) {}\ndeclare main() {}",
            |f| f.code.push(Inst::Release(0)),
            "replaced immediately",
        );
        corrupt(
            "declare f(x:ref int):int { return x }\ndeclare main() {}",
            |f| f.code[0] = Inst::Address(0, Mode::Shared),
            "expected owned",
        );
    }

    #[test]
    fn call_and_return_cannot_duplicate_owners() {
        corrupt(
            r#"declare main() { both("a","b") }
declare both(a:string,b:string) {}"#,
            |f| {
                let Inst::Call(_, args) = f.code.last_mut().unwrap() else {
                    panic!()
                };
                args[1] = args[0];
            },
            "expected owned",
        );
        corrupt(
            "declare pass(x:string):string { return x }\ndeclare main() {}",
            |f| f.code.push(Inst::Drop(0)),
            "expected owned",
        );
    }
}
