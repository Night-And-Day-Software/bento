@bake("../syntax/ast.b")
@bake("../syntax/parser.b")
@bake(container)

pub struct Claim {
    pub owner:string
    pub requirement:int
    pub block:int
}
declare error_at(nodes:ref List<ast.Node>, site:int, message:string):parser.Diagnostic {
    const n = nodes.borrow(site)
    if n.file != "" { return parser.Diagnostic { start:n.start; end:n.end; message:"{n.file}: {message}" } }
    return parser.Diagnostic { start:n.start; end:n.end; message:message }
}
declare find(nodes:ref List<ast.Node>, name:string):int {
    for i in 0..nodes.len() {
        const n = nodes.borrow(i)
        if n.kind == "Trait" && n.text == name { return i }
    }
    return -1
}
pub declare implements(nodes:ref List<ast.Node>, claims:ref List<Claim>, ty:string, name:string):boolean {
    const base = container.family(ty.clone())
    for i in 0..claims.len() {
        const claim = claims.borrow(i)
        const tr = nodes.borrow(claim.requirement)
        if tr.text == name && (claim.owner == ty || claim.owner == base) { return true }
    }
    return false
}
-- Record nominal conformance before checking signatures, independent of
-- source order. Only methods in the claiming block satisfy a requirement.
pub declare collect(nodes:ref List<ast.Node>):Result<List<Claim>,parser.Diagnostic> {
    var claims = List<Claim>.new()
    for i in 0..nodes.len() {
        const n = nodes.borrow(i)
        if n.kind == "TraitBound" && find(ref nodes, n.text.clone()) < 0 { return Err(error_at(ref nodes, i, "unknown trait")) }
        if n.kind != "Function" && n.kind != "RecordDecl" && n.kind != "Enum" && n.kind != "Trait" && n.kind != "Impl" && n.kind != "Method" { continue }
        var names = List<string>.new()
        var first_id = true
        for j in 0..n.children.len() {
            const id = n.children.get(j)
            const part = nodes.borrow(id)
            if part.kind == "TypeParam" {
                if n.kind == "Trait" || n.kind == "Method" { return Err(error_at(ref nodes, id, "generic traits and independent method parameters are unsupported")) }
                if part.text == "Self" || container.position(ref names, part.text.clone()) >= 0 { return Err(error_at(ref nodes, id, "duplicate or reserved type parameter")) }
                names.push(part.text.clone())
            }
            if part.kind != "Id" || part.mode != "" { continue }
            const explicit = n.kind == "Impl" && n.mode == "trait" && first_id
            first_id = false
            if !explicit && !(n.kind == "RecordDecl" && j > 0) { continue }
            const tr = find(ref nodes, part.text.clone())
            if tr < 0 { return Err(error_at(ref nodes, id, "unknown trait")) }
            for k in 0..claims.len() {
                const old = claims.borrow(k)
                if old.owner == n.text && old.requirement == tr { return Err(error_at(ref nodes, id, "duplicate trait implementation")) }
            }
            claims.push(Claim { owner:n.text.clone(); requirement:tr; block:i })
        }
    }
    return Ok(claims)
}
declare method(nodes:ref List<ast.Node>, block:int, name:string):int {
    const n = nodes.borrow(block)
    for j in 0..n.children.len() {
        const id = n.children.get(j)
        const member = nodes.borrow(id)
        if member.kind == "Method" && member.text == name { return id }
    }
    return -1
}
declare matches(types:ref List<string>, modes:ref List<string>, expected:int, actual:int, tr:string, owner:string):boolean {
    if modes.get(expected) != modes.get(actual) { return false }
    if types.get(expected) == tr { return types.get(actual) == owner }
    return types.get(expected) == types.get(actual)
}
pub declare validate(nodes:ref List<ast.Node>, types:ref List<string>, modes:ref List<string>, claims:ref List<Claim>):Option<parser.Diagnostic> {
    for i in 0..claims.len() {
        const claim = claims.borrow(i)
        const block = nodes.borrow(claim.block)
        const tr = nodes.borrow(claim.requirement)
        if block.kind == "Impl" {
            for j in 0..block.children.len() {
                const id = block.children.get(j)
                const item = nodes.borrow(id)
                if item.kind == "Method" && method(ref nodes, claim.requirement, item.text.clone()) < 0 {
                    return Some(error_at(ref nodes, id, "method is not a member of the trait"))
                }
            }
        }
        for j in 1..tr.children.len() {
            const id = tr.children.get(j)
            const req = nodes.borrow(id)
            if req.kind != "Method" { continue }
            const impl_id = method(ref nodes, claim.block, req.text.clone())
            if impl_id < 0 { return Some(error_at(ref nodes, claim.block, "missing method '{req.text}'")) }
            const actual = nodes.borrow(impl_id)
            if block.kind == "RecordDecl" && actual.mode != "pub" { return Some(error_at(ref nodes, impl_id, "expected public method")) }
            var valid = matches(ref types, ref modes, id, impl_id, tr.text.clone(), claim.owner.clone())
            var count = 0
            for k in 1..req.children.len() {
                const arg = req.children.get(k)
                const param = nodes.borrow(arg)
                if param.kind != "Parameter" { continue }
                count += 1
                if k >= actual.children.len() { valid = false; break }
                const other = actual.children.get(k)
                const p = nodes.borrow(other)
                if p.kind != "Parameter" || (k == 1 && p.text != "self") || !matches(ref types, ref modes, arg, other, tr.text.clone(), claim.owner.clone()) { valid = false }
            }
            for k in 1..actual.children.len() {
                const p = nodes.borrow(actual.children.get(k))
                if p.kind == "Parameter" { count -= 1 }
            }
            if !valid || count != 0 { return Some(error_at(ref nodes, impl_id, "expected signature matching trait '{tr.text}'")) }
        }
    }
    return None
}
