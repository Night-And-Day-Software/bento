@bake("../semantic/container.b")
@bake("../semantic/semantic.b")
@bake(std.bytes)

pub struct Field {
    pub name:string
    pub ty:string
}

-- Flat values use one machine word per member in declaration order.
pub declare fields(m:ref semantic.Module, ty:string):List<Field> {
    var out = List<Field>.new()
    const family = container.family(ty.clone())
    if family == "[" {
        const part = container.slot(ty.clone(), 1)
        const length = container.slot(ty, 2)
        const digits = bytes.from_utf8(ref length.0)
        var count = 0
        for i in 0..digits.len() {
            count = count * 10 + (digits.get(i) as int) - 48
            if count > 4096 { return out }
        }
        for i in 0..count { out.push(Field { name:"{i}"; ty:part.0.clone() }) }
        return out
    }
    if family == "(" {
        var i = 0
        loop {
            const part = container.slot(ty.clone(), i + 1)
            if part.0 == "" { return out }
            out.push(Field { name:"{i}"; ty:part.0 })
            i += 1
        }
    }
    for i in 0..m.nodes.len() {
        const record = m.nodes.borrow(i)
        if record.kind != "RecordDecl" || record.text != ty { continue }
        for j in 1..record.children.len() {
            const id = record.children.get(j)
            const member = m.nodes.borrow(id)
            if member.kind != "Member" { continue }
            if m.modes.get(id) != "" { return List<Field>.new() }
            out.push(Field { name:member.text.clone(); ty:m.types.get(id) })
        }
        break
    }
    return out
}

pub declare index(fields:ref List<Field>, name:string):int {
    for i in 0..fields.len() {
        const f = fields.borrow(i)
        if f.name == name { return i }
    }
    return -1
}
