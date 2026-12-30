@bake("../semantic/semantic.b")
@bake("../semantic/container.b")

pub declare targets(m:ref semantic.Module, ty:string):List<int> {
    var out = List<int>.new()
    if semantic.closure_type(ref ty) {
        for i in 0..m.nodes.len() {
            const node = m.nodes.borrow(i)
            if node.kind == "Closure" && ty == "$closure{i}" { out.push(i); break }
        }
    } else {
        for j in 0..m.dispatch.len() {
            const target = m.dispatch.borrow(j)
            if target.signature == ty { out.push(target.body) }
        }
    }
    return out
}

pub declare captures(m:ref semantic.Module, target:int):List<int> {
    var out = List<int>.new()
    for j in 0..m.captures.len() {
        const id = m.captures.get(j)
        const slot = m.nodes.borrow(id)
        if slot.children.get(0) == target { out.push(id) }
    }
    return out
}

pub declare output(m:ref semantic.Module, site:int):string {
    const f = m.nodes.borrow(site)
    if f.kind != "Closure" { return m.types.get(site) }
    var index = 1
    for j in 0..f.children.len() {
        const arg = m.nodes.borrow(f.children.get(j))
        if arg.kind == "Parameter" { index += 1 }
    }
    const part = container.slot(f.text.clone(), index)
    return part.0
}
