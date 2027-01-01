//! Only methods in the compiler-supplied prelude can access opaque heap slots.
use super::*;

#[derive(Clone, Copy, Debug)]
pub enum HeapOp {
    New(usize),
    Len,
    Push,
    Get(bool, Mode),
    Set(bool),
    Pop,
    IntoInner,
    Clear,
}

pub(super) fn intrinsic(f: &syntax::Function, cx: &Context<'_>) -> Result<Option<Action>> {
    let Some(owner) = &f.owner else {
        return Ok(None);
    };
    let (kind, args) = generics::parts(owner);
    if f.name.1.start != f.name.1.end || !matches!(kind, "Box" | "List") || !f.body.is_empty() {
        return Ok(None);
    }
    let indexed = kind == "List";
    let method = f.name.0.rsplit('.').next().unwrap();
    let op = match method {
        "new" => HeapOp::New(usize::from(!indexed)),
        "len" => HeapOp::Len,
        "push" => HeapOp::Push,
        "get" => HeapOp::Get(indexed, Mode::Owned),
        "borrow" => HeapOp::Get(indexed, Mode::Shared),
        "borrow_mut" => HeapOp::Get(indexed, Mode::Exclusive),
        "set" => HeapOp::Set(indexed),
        "take_last" => HeapOp::Pop,
        "into_inner" => HeapOp::IntoInner,
        "clear" => HeapOp::Clear,
        _ if method.starts_with("$literal") => HeapOp::New(f.params.len()),
        _ => return Err((f.name.1, "unknown heap method".into())),
    };
    Ok(Some(Action::Heap(
        op,
        cx.layouts[args[0]].iter().map(|s| s.1).collect(),
    )))
}

impl HeapOp {
    // Intrinsics transfer all owned parameters and return directly using the
    // ordinary function ABI. Verify the entire flattened signature before emission.
    pub fn valid(
        self,
        item: &[Ty],
        slots: &[Slot],
        scalar: Option<Ty>,
        record: &[Ty],
        modes: &[Mode],
    ) -> bool {
        use HeapOp::*;
        use Mode::*;
        let mut input = vec![];
        let mut output = vec![];
        let mut mode = Owned;
        if !matches!(self, New(_)) {
            let receiver = match self {
                Len | Get(_, Owned | Shared) => Shared,
                IntoInner => Owned,
                _ => Exclusive,
            };
            input.push((Ty::Heap, receiver));
        }
        if matches!(self, Get(true, _) | Set(true)) {
            input.push((Ty::Int, Owned));
        }
        let count = match self {
            New(n) => n,
            Push | Set(_) => 1,
            _ => 0,
        };
        for _ in 0..count {
            input.extend(item.iter().map(|&t| (t, Owned)));
        }
        match self {
            New(_) => output.push(Ty::Heap),
            Get(_, m) => {
                output.extend_from_slice(item);
                mode = m;
            }
            Pop | IntoInner => output.extend_from_slice(item),
            Len => output.push(Ty::Int),
            _ => {}
        }
        !item.is_empty()
            && input.into_iter().eq(slots.iter().map(|s| (s.ty, s.mode)))
            && output
                .iter()
                .copied()
                .eq(scalar.into_iter().chain(record.iter().copied()))
            && modes.len() == output.len()
            && modes.iter().all(|&m| m == mode)
    }
}
