@bake("../semantic/container.b")
@bake("../semantic/semantic.b")
@bake("../syntax/parser.b")
@bake(std.bytes)

-- A signature is flattened into borrowed leaves. Paths start with a dot
-- so a field named "a" never matches a sibling named "ab".
pub struct Leaf {
    pub owner:int
    pub slot:int
    pub path:string
    pub life:string
    pub mode:string
    pub ty:string
}

declare names(m:ref semantic.Module, owner:int):List<string> {
    const decl = m.nodes.borrow(owner)
    var out = List<string>.new()
    for j in 1..decl.children.len() {
        const n = m.nodes.borrow(decl.children.get(j))
        if n.mode == "lifetime" { out.push(n.text.clone()) }
    }
    return out
}
declare index(items:ref List<string>, key:string):int {
    for j in 0..items.len() { if items.get(j) == key { return j } }
    return -1
}
declare outlives(m:ref semantic.Module, owner:int, from:string, to:string):boolean {
    const decl = m.nodes.borrow(owner)
    var current = from
    for step in 0..decl.children.len() {
        if current == to { return true }
        var found = false
        for j in 2..decl.children.len() {
            const bound = m.nodes.borrow(decl.children.get(j))
            if bound.mode != "bound" { continue }
            const prev = m.nodes.borrow(decl.children.get(j - 1))
            if prev.text == current { current = bound.text.clone(); found = true; break }
        }
        if !found { return false }
    }
    return false
}
declare error_at(m:ref semantic.Module, i:int, msg:string):parser.Diagnostic {
    const n = m.nodes.borrow(i)
    return parser.Diagnostic { start:n.start; end:n.end; message:msg }
}

-- A cycle behind a heap container can be entirely owned. Check the
-- reachable type graph before diagnosing unbounded lifetime expansion.
declare contains_loan(m:ref semantic.Module, spec:int):boolean {
    var work = List<int>.new()
    work.push(spec)
    var cursor = 0
    while cursor < work.len() {
        const id = work.get(cursor)
        var seen = false
        for j in 0..cursor { if work.get(j) == id { seen = true; break } }
        cursor += 1
        if seen { continue }
        const node = m.nodes.borrow(id)
        if node.mode != "" { return true }
        for j in 0..node.children.len() {
            const child = m.nodes.borrow(node.children.get(j))
            if child.kind == "Type" { work.push(node.children.get(j)) }
        }
        const target = m.targets.get(id)
        if target < 0 { continue }
        const record = m.nodes.borrow(target)
        if record.kind != "RecordDecl" { continue }
        for j in 1..record.children.len() {
            const member = m.nodes.borrow(record.children.get(j))
            if member.kind == "Member" { work.push(member.children.get(1)) }
        }
    }
    return false
}

-- Substitute record lifetime arguments positionally at every nesting level.
declare expand(m:ref semantic.Module, out:ref mut List<Leaf>, owner:int, slot:int, spec:int, path:string, scope:int, args:ref List<string>, types:ref List<string>, depth:int):Option<parser.Diagnostic> {
    if depth > 64 {
        if !contains_loan(ref m, spec) { return None }
        return Some(error_at(ref m, spec, "recursive borrowed record"))
    }
    const n = m.nodes.borrow(spec)
    const params = names(ref m, scope)
    const record = m.targets.get(spec)
    const parameters = semantic.parameters(ref m, scope)
    const concrete = container.substitute(m.types.get(spec), ref parameters, ref types)
    var actual = List<string>.new()
    for j in 0..n.children.len() {
        const id = m.nodes.borrow(n.children.get(j))
        if id.mode != "lifetime" { continue }
        const pos = index(ref params, id.text.clone())
        if pos < 0 { return Some(error_at(ref m, n.children.get(j), "undeclared lifetime")) }
        actual.push(args.get(pos))
    }
    if n.mode != "" {
        var life = ""
        if actual.len() > 0 { life = actual.get(0) }
        if life == "" && slot >= 0 { life = "#{slot}{path}" }
        out.push(Leaf { owner:owner; slot:slot; path:path; life:life; mode:n.mode.clone(); ty:concrete })
        return None
    }
    const family = container.family(m.types.get(spec))
    if family == "List" || family == "Box" || family == "Option" || family == "Result" {
        for j in 1..n.children.len() {
            var tag = "item"
            if family == "Option" { tag = "Some" }
            if family == "Result" {
                tag = "Ok"
                if j == 2 { tag = "Err" }
            }
            match expand(ref m, ref mut out, owner, slot, n.children.get(j), "{path}.{tag}", scope, ref args, ref types, depth + 1) {
                case Some(e) { return Some(e) }
                case None {}
            }
        }
        return None
    }
    if record < 0 { return None }
    const decl = m.nodes.borrow(record)
    if decl.kind != "RecordDecl" { return None }
    const formal = names(ref m, record)
    const vars = semantic.parameters(ref m, record)
    const fields = container.arguments(concrete, vars.len())
    if slot < 0 && actual.len() == 0 && formal.len() == 1 { actual.push("") }
    if formal.len() != actual.len() { return Some(error_at(ref m, spec, "record lifetime argument count mismatch")) }
    for j in 2..decl.children.len() {
        const bound = m.nodes.borrow(decl.children.get(j))
        if bound.mode != "bound" { continue }
        const prev = m.nodes.borrow(decl.children.get(j - 1))
        const from = index(ref formal, prev.text.clone())
        const to = index(ref formal, bound.text.clone())
        if from < 0 || to < 0 { return Some(error_at(ref m, record, "undeclared lifetime")) }
        if !outlives(ref m, owner, actual.get(from), actual.get(to)) { return Some(error_at(ref m, spec, "record violates input lifetime bound")) }
    }
    for j in 1..decl.children.len() {
        const field = m.nodes.borrow(decl.children.get(j))
        if field.kind != "Member" { continue }
        match expand(ref m, ref mut out, owner, slot, field.children.get(1), "{path}.{field.text}", record, ref actual, ref fields, depth + 1) {
            case Some(e) { return Some(e) }
            case None {}
        }
    }
    return None
}

pub declare compatible(m:ref semantic.Module, input:ref Leaf, output:ref Leaf):boolean {
    if output.mode == "mut" && input.mode != "mut" { return false }
    if input.ty != output.ty {
        var aggregate = false
        for j in 0..m.nodes.len() {
            const n = m.nodes.borrow(j)
            if n.kind == "RecordDecl" && (n.text == input.ty || n.text == container.family(input.ty.clone())) { aggregate = true; break }
        }
        if !aggregate { return false }
    }
    return outlives(ref m, input.owner, input.life.clone(), output.life.clone())
}

pub declare signatures(m:ref semantic.Module):Result<List<Leaf>,parser.Diagnostic> {
    var out = List<Leaf>.new()
    for i in 0..m.nodes.len() {
        const decl = m.nodes.borrow(i)
        if decl.kind != "Function" && decl.kind != "Method" && decl.kind != "RecordDecl" { continue }
        const params = names(ref m, i)
        const types = semantic.parameters(ref m, i)
        for j in 0..params.len() {
            if index(ref params, params.get(j)) != j { return Err(error_at(ref m, i, "duplicate lifetime")) }
        }
        const start = out.len()
        for j in 1..decl.children.len() {
            const id = decl.children.get(j)
            const n = m.nodes.borrow(id)
            if n.mode == "bound" && index(ref params, n.text.clone()) < 0 { return Err(error_at(ref m, id, "undeclared lifetime")) }
            var spec = id
            var slot = -1
            if n.kind == "Parameter" || n.kind == "Member" {
                if n.children.len() < 2 {
                    if n.text == "self" && m.modes.get(id) != "" {
                        out.push(Leaf { owner:i; slot:id; path:""; life:"#self"; mode:m.modes.get(id); ty:m.types.get(id) })
                    }
                    continue
                }
                spec = n.children.get(1)
                slot = id
            } else { if n.kind != "Type" { continue } }
            match expand(ref m, ref mut out, i, slot, spec, "", i, ref params, ref types, 0) {
                case Some(e) { return Err(e) }
                case None {}
            }
        }
        for j in start..out.len() {
            var dest = out.get(j)
            if dest.slot >= 0 { continue }
            if dest.life == "" {
                if j != start + 1 { return Err(error_at(ref m, i, "expected unambiguous input lifetime")) }
                const input = out.borrow(start)
                dest.life = input.life.clone()
            }
            var valid = false
            for k in start..j {
                const input = out.borrow(k)
                if input.slot >= 0 && compatible(ref m, ref input, ref dest) { valid = true }
            }
            if !valid { return Err(error_at(ref m, i, "result violates input lifetime")) }
            out.set(j, dest)
        }
    }
    return Ok(out)
}

pub declare inside(m:ref semantic.Module, outer:int, inner:int):boolean {
    const a = m.nodes.borrow(outer)
    const b = m.nodes.borrow(inner)
    return a.file == b.file && a.start <= b.start && b.end <= a.end
}
pub declare prefix(path:string, base:string):boolean {
    const a = bytes.from_utf8(ref path)
    const b = bytes.from_utf8(ref base)
    if b.len() > a.len() { return false }
    for i in 0..b.len() { if a.get(i) != b.get(i) { return false } }
    return a.len() == b.len() || a.get(b.len()) == 46
}
pub declare strip(path:string, base:string):string {
    if !prefix(path.clone(), base.clone()) { return "" }
    const a = bytes.from_utf8(ref path)
    const b = bytes.from_utf8(ref base)
    var suffix = List<u8>.new()
    for i in b.len()..a.len() { suffix.push(a.get(i)) }
    match bytes.to_utf8(ref suffix) {
        case Ok(value) { return value }
        case Err(e) { panic(e) }
    }
}
-- Walk enclosing literals from the expression to its destination.
pub declare destination(m:ref semantic.Module, site:int, holder:int, leaf:string):string {
    var path = leaf
    var i = site + 1
    while i < m.nodes.len() && i != holder {
        const n = m.nodes.borrow(i)
        if inside(ref m, i, site) {
            if n.kind == "Assign" {
                var lhs = n.children.get(0)
                loop {
                    const part = m.nodes.borrow(lhs)
                    if part.kind == "Index" && container.heap(m.types.get(part.children.get(0))) {
                        path = ".item{path}"
                        lhs = part.children.get(0)
                        continue
                    }
                    if part.kind != "Field" { break }
                    const field = m.nodes.borrow(part.children.get(1))
                    path = ".{field.text}{path}"
                    lhs = part.children.get(0)
                }
                break
            }
            if n.kind == "Call" || n.kind == "Block" { break }
            if n.kind == "Array" && container.family(m.types.get(i)) == "List" { path = ".item{path}" }
            if n.kind == "Record" {
                var j = 2
                while j < n.children.len() {
                    if inside(ref m, n.children.get(j), site) {
                        const field = m.nodes.borrow(n.children.get(j - 1))
                        path = ".{field.text}{path}"
                        break
                    }
                    j += 2
                }
            }
        }
        i += 1
    }
    return path
}
pub declare outputs(m:ref semantic.Module, leaves:ref List<Leaf>, call:int, site:int, path:string):List<string> {
    var paths = List<string>.new()
    const target = m.targets.get(call)
    const n = m.nodes.borrow(call)
    if n.mode == "fn" || n.mode == "fnmut" {
        -- A local receiver or borrowed argument can back a result.
        -- Erased signatures have only owned inputs and outputs.
        if m.modes.get(call) != "" { paths.push(path.clone()) }
        return paths
    }
    if target < 0 {
        const callee = m.nodes.borrow(n.children.get(0))
        if callee.text == "Some" || callee.text == "Ok" || callee.text == "Err" {
            paths.push(".{callee.text}{path}")
        }
        if callee.kind == "Field" {
            const method = m.nodes.borrow(callee.children.get(1))
            const base = callee.children.get(0)
            if method.text == "clone" && m.types.get(call) != "string" { paths.push(path.clone()) }
            if method.text == "new" && container.heap(m.types.get(call)) { paths.push(".item{path}") }
            if container.heap(m.types.get(base)) {
                if inside(ref m, base, site) {
                    if method.text == "borrow" || method.text == "borrow_mut" {
                        paths.push(strip(path.clone(), ".item"))
                    }
                    if prefix(path.clone(), ".item") {
                        const inner = strip(path.clone(), ".item")
                        if method.text == "get" || method.text == "into_inner" { paths.push(inner.clone()) }
                        if method.text == "pop" { paths.push(".Some{inner}") }
                    }
                } else {
                    if method.text == "push" || method.text == "set" {
                        var dest = ".item{path}"
                        var root = base
                        loop {
                            const part = m.nodes.borrow(root)
                            if part.kind != "Field" { break }
                            const field = m.nodes.borrow(part.children.get(1))
                            dest = ".{field.text}{dest}"
                            root = part.children.get(0)
                        }
                        paths.push(dest)
                    }
                }
            }
        }
        return paths
    }
    const decl = m.nodes.borrow(target)
    var arg = 1
    for j in 1..decl.children.len() {
        const slot = decl.children.get(j)
        const param = m.nodes.borrow(slot)
        if param.kind != "Parameter" { continue }
        var pos = arg
        if param.text == "self" { pos = 0 } else { arg += 1 }
        if pos >= n.children.len() || !inside(ref m, n.children.get(pos), site) { continue }
        -- A type variable can stand for an entire borrowed container.
        const vars = semantic.parameters(ref m, target)
        if vars.len() > 0 && m.types.get(slot) == m.types.get(target) && param.kind == "Parameter" {
            paths.push(path.clone())
        }
        for k in 0..leaves.len() {
            const input = leaves.borrow(k)
            if input.slot != slot || input.path != path { continue }
            for t in 0..leaves.len() {
                const output = leaves.borrow(t)
                if output.owner == target && output.slot < 0 && compatible(ref m, ref input, ref output) {
                    paths.push(output.path.clone())
                }
            }
        }
    }
    return paths
}
