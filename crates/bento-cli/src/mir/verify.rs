//! Forward dataflow over MIR basic blocks. A read needs definite initialization.
//! Cleanup needs possible initialization, and uses a null pointer as a drop flag.
//! A backward pass determines which reference bindings remain in use.
use super::{Body, Error, Inst, Mode, Reg, Ty};
use anyhow::{Context, Result, bail, ensure};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Loan {
    mode: Mode,
    ty: Ty,
    parents: Vec<usize>,
    roots: Vec<usize>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Register {
    Value(Ty),
    View,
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
// Live-in sets include uses on loop back edges. A stored reference has
// one definition (Pin). Writing through it uses the address, never rebinds it.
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
                Inst::Exit(_) | Inst::ReturnRecord(_) => HashSet::new(),
                _ => live[pc + 1].clone(),
            };
            match *inst {
                Inst::Pin(i, _) | Inst::End(i) => {
                    next.remove(&i);
                }
                Inst::Address(i, _)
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
fn transfer_result(f: &Body, regs: &mut Regs, r: Reg, t: Ty) -> Result<()> {
    if f.output == Mode::Owned {
        return consume(regs, r, t);
    }
    let loan = address(regs, r)?;
    ensure!(
        loan.ty == t && loan.mode == f.output,
        "reference return mismatch"
    );
    ensure!(
        !loan.roots.is_empty() && loan.roots.iter().all(|i| f.sources.contains(i)),
        "returned reference violates input lifetime or refers to a local"
    );
    Ok(())
}
fn finish(f: &Body, slots: &[State], regs: &mut Regs, result: Option<Reg>) -> Result<()> {
    match (f.result_ty, result) {
        (Some(t), Some(r)) => transfer_result(f, regs, r, t)?,
        (None, None) => (),
        _ => bail!("return type mismatch"),
    }
    for (i, (slot, state)) in f.slots.iter().zip(slots).enumerate() {
        if i < f.params && slot.mode != Mode::Owned {
            ensure!(state.live, "borrowed slot emptied");
        } else if slot.ty == Ty::String || slot.mode != Mode::Owned {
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
            ensure!(a.loan == b.loan, "incompatible lexical loans at join");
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
        let mut pc = start;
        loop {
            *at = pc;
            let Some(inst) = f.code.get(pc) else {
                ensure!(f.record.is_empty(), "missing record return");
                finish(f, &slots, &mut regs, f.result)?;
                break;
            };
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
                Inst::Exit(r) => {
                    ensure!(f.record.is_empty(), "missing record return");
                    finish(f, &slots, &mut regs, r)?;
                    break;
                }
                Inst::Boolean(_) => out = Some(Value(Ty::Boolean)),
                Inst::Int(_) => out = Some(Value(Ty::Int)),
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
                            if slot.ty == Ty::String {
                                ensure!(
                                    matches!(f.code.get(pc+1),Some(Inst::Print(Ty::String,r)|Inst::Clone(r)) if *r==pc),
                                    "escaping string view"
                                );
                                out = Some(View);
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
                Inst::Pin(i, r) => {
                    let slot = f.slots.get(i).context("unknown alias")?;
                    let loan = address(&mut regs, r)?;
                    ensure!(
                        !slots[i].written && slot.mode == loan.mode && slot.ty == loan.ty,
                        "invalid reference binding"
                    );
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
                    if matches!(inst, Inst::Release(_)) {
                        ensure!(
                            slot.ty == Ty::String && slot.mode != Mode::Shared,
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
                            slot.ty != Ty::String || !state.maybe,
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
                    let mut parents = vec![];
                    let mut roots = vec![];
                    for (i, (&r, param)) in args.iter().zip(&callee.slots).enumerate() {
                        if param.mode == Mode::Owned {
                            consume(&mut regs, r, param.ty)?;
                        } else {
                            let loan = address(&mut regs, r)?;
                            ensure!(
                                loan.mode == param.mode && loan.ty == param.ty,
                                "reference mismatch"
                            );
                            if callee.sources.contains(&i) {
                                parents.extend(loan.parents);
                                roots.extend(loan.roots);
                            }
                        }
                    }
                    parents.sort_unstable();
                    parents.dedup();
                    roots.sort_unstable();
                    roots.dedup();
                    let returned = |ty| {
                        if callee.output == Mode::Owned {
                            Value(ty)
                        } else {
                            Address(Loan {
                                mode: callee.output,
                                ty,
                                parents: parents.clone(),
                                roots: roots.clone(),
                            })
                        }
                    };
                    if !callee.record.is_empty() {
                        out = Some(Record(
                            callee.record.iter().map(|&ty| Some(returned(ty))).collect(),
                        ));
                    } else {
                        out = callee.result_ty.map(returned);
                    }
                }
                Inst::ReadRef(r) => {
                    let loan = address(&mut regs, r)?;
                    if loan.ty == Ty::String {
                        ensure!(
                            matches!(f.code.get(pc+1),Some(Inst::Print(Ty::String,x)) if *x==pc),
                            "escaping reference view"
                        );
                        out = Some(View);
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
                    for (&r, &ty) in fields.iter().zip(&f.record) {
                        transfer_result(f, &mut regs, r, ty)?;
                    }
                    finish(f, &slots, &mut regs, None)?;
                    break;
                }
                Inst::Discard(r) => {
                    ensure!(
                        matches!(
                            regs.remove(&r),
                            Some(Address(_) | Value(Ty::Boolean | Ty::Int))
                        ),
                        "cannot discard owner"
                    );
                }
                Inst::CheckedAdd(a, b) | Inst::Compare(_, a, b) => {
                    consume(&mut regs, a, Ty::Int)?;
                    consume(&mut regs, b, Ty::Int)?;
                    out = Some(Value(if matches!(inst, Inst::Compare(..)) {
                        Ty::Boolean
                    } else {
                        Ty::Int
                    }));
                }
                Inst::Clone(r) => {
                    ensure!(regs.remove(&r) == Some(View), "invalid clone");
                    out = Some(Value(Ty::String));
                }
                Inst::Print(ty, r) => {
                    if ty == Ty::String && regs.get(&r) == Some(&View) {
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
        let mut at = 0;
        body(f, functions, &mut at)
            .map_err(|e| (f.spans.get(at).copied().unwrap_or(f.span), e.to_string()))?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{hir, mir, syntax};

    fn corrupt(source: &str, edit: impl FnOnce(&mut Body), expected: &str) {
        let ast = syntax::parse(source).unwrap();
        let mut bodies = mir::check(hir::resolve(&ast).unwrap()).unwrap().0;
        edit(&mut bodies[0]);
        let err = program(&bodies).unwrap_err().1;
        assert!(format!("{err:#}").contains(expected), "{err:#}");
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
