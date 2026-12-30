@bake("../semantic/semantic.b")
@bake("../semantic/container.b")
@bake(mir)

-- One level of a destruction plan. Child types are expanded on demand so
-- recursive heap elements never require an infinite static plan.
pub struct Action {
    pub kind:string
    pub target:int
    pub name:string
    pub ty:string
}

declare add(out:ref mut List<Action>, kind:string, target:int, name:string, ty:string) {
    out.push(Action { kind:kind; target:target; name:name; ty:ty })
}

-- Selector names the active variant or the concrete callable environment.
pub declare plan(m:ref semantic.Module, ty:string, selector:string):List<Action> {
    var out = List<Action>.new()
    const method = mir.destructor(ref m, ty.clone())
    if method >= 0 { add(ref mut out, "CallDrop", method, "", ty.clone()) }
    if ty == "string" { add(ref mut out, "FreeString", -1, "", ty); return out }
    const family = container.family(ty.clone())
    if family == "[" {
        const element = container.slot(ty.clone(), 1)
        const count = container.slot(ty, 2)
        if element.1 == "" { add(ref mut out, "ArrayReverse", -1, count.0, element.0) }
        return out
    }
    if family == "(" {
        var size = 0
        loop {
            const item = container.slot(ty.clone(), size + 1)
            if item.0 == "" { break }
            size += 1
        }
        while size > 0 {
            const item = container.slot(ty.clone(), size)
            size -= 1
            if item.1 == "" { add(ref mut out, "Field", -1, "{size}", item.0) }
        }
        return out
    }
    if family == "Box" || family == "List" {
        const part = container.slot(ty.clone(), 1)
        if part.1 == "" { add(ref mut out, "Elements", -1, "", part.0) }
        add(ref mut out, "FreeStorage", -1, "", ty)
        return out
    }
    if family == "Option" || family == "Result" {
        if family == "Option" && selector == "None" { return out }
        var index = 1
        if family == "Result" && selector == "Err" { index = 2 }
        if family == "Option" && selector != "Some" { panic("invalid Option tag") }
        if family == "Result" && selector != "Ok" && selector != "Err" { panic("invalid Result tag") }
        const part = container.slot(ty, index)
        if part.1 == "" { add(ref mut out, "Payload", -1, selector, part.0) }
        return out
    }
    if family == "fn" || family == "fnmut" || semantic.closure_type(ref ty) {
        var env = ty.clone()
        if family == "fn" || family == "fnmut" { env = selector }
        var pos = m.captures.len()
        while pos > 0 {
            pos -= 1
            const id = m.captures.get(pos)
            const slot = m.nodes.borrow(id)
            if slot.mode == "" && m.types.get(slot.children.get(0)) == env {
                add(ref mut out, "Capture", id, slot.text.clone(), m.types.get(id))
            }
        }
        return out
    }
    for i in 0..m.nodes.len() {
        const node = m.nodes.borrow(i)
        if node.kind != "RecordDecl" && node.kind != "Enum" { continue }
        if node.text != ty { continue }
        var j = node.children.len()
        while j > 1 {
            j -= 1
            const id = node.children.get(j)
            const part = m.nodes.borrow(id)
            if part.kind == "Member" && m.modes.get(id) == "" {
                add(ref mut out, "Field", id, part.text.clone(), m.types.get(id))
            }
            if part.kind == "Variant" && part.text == selector {
                var p = part.children.len()
                while p > 1 {
                    p -= 1
                    const field = part.children.get(p)
                    if m.modes.get(field) == "" { add(ref mut out, "Payload", field, selector.clone(), m.types.get(field)) }
                }
                return out
            }
        }
        if node.kind == "Enum" { panic("unknown active variant") }
        break
    }
    return out
}

-- A replacement carries the destination expression's type, while exits
-- carry the declaration's type and temporaries carry their expression type.
pub declare type_of(m:ref semantic.Module, op:ref mir.Op):string {
    if op.kind == "DropTemp" { return m.types.get(op.site) }
    if op.kind != "DropLive" { panic("expected a cleanup instruction") }
    if op.path.len() > 0 { return m.types.get(op.site) }
    return m.types.get(op.root)
}
