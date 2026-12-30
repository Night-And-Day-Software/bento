@bake("../semantic/semantic.b")
@bake("../semantic/container.b")

pub struct Variant {
    pub name:string
    pub payload:List<string>
}

-- Each variant has disjoint storage. Inactive slots are always zero.
pub declare variants(m:ref semantic.Module, ty:string):List<Variant> {
    var out = List<Variant>.new()
    const family = container.family(ty.clone())
    if family == "Option" || family == "Result" {
        for j in 1..3 {
            var fields = List<string>.new()
            var name = "Ok"
            if j == 2 { name = "Err" }
            if family == "Option" {
                name = "Some"
                if j == 2 { name = "None" }
            }
            if name != "None" {
                const part = container.slot(ty.clone(), j)
                if part.1 != "" { return List<Variant>.new() }
                fields.push(part.0)
            }
            out.push(Variant { name:name; payload:fields })
        }
        return out
    }
    for j in 0..m.nodes.len() {
        const decl = m.nodes.borrow(j)
        if decl.kind != "Enum" || decl.text != ty { continue }
        for pos in 1..decl.children.len() {
            const item = m.nodes.borrow(decl.children.get(pos))
            if item.kind != "Variant" { continue }
            var fields = List<string>.new()
            for k in 1..item.children.len() {
                const id = item.children.get(k)
                if m.modes.get(id) != "" { return List<Variant>.new() }
                fields.push(m.types.get(id))
            }
            out.push(Variant { name:item.text.clone(); payload:fields })
        }
        break
    }
    return out
}

pub declare index(items:ref List<Variant>, name:string):int {
    for j in 0..items.len() {
        const v = items.borrow(j)
        if v.name == name { return j }
    }
    return -1
}

pub declare context(m:ref semantic.Module, label:int):(int,int) {
    for j in 0..m.nodes.len() {
        const stmt = m.nodes.borrow(j)
        if stmt.kind != "Match" { continue }
        for k in 1..stmt.children.len() {
            const id = stmt.children.get(k)
            const arm = m.nodes.borrow(id)
            if arm.children.get(0) == label || arm.children.get(1) == label { return (stmt.children.get(0), id) }
        }
    }
    return (-1, -1)
}
