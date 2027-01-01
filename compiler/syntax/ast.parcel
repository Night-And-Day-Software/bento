@bake(parser)
@bake(std.bytes)
@bake(lexer)

-- Node indices are stable within one module. Children are in source order.
pub struct Node {
    pub kind:string
    pub file:string
    pub global_name:string
    pub text:string
    pub mode:string
    pub start:int
    pub end:int
    pub children:List<int>
}

pub declare slice(data:ref List<u8>, start:int, end:int):string {
    var out = List<u8>.new()
    for i in start..end { out.push(data.get(i)) }
    match bytes.to_utf8(ref out) {
        case Ok(value) { return value }
        case Err(message) { panic(message) }
    }
}

-- Retain reference mode separately. Lifetime arguments belong to ownership.
declare annotation(raw:ref string):(string,string) {
    const data = bytes.from_utf8(ref raw)
    var mode = ""
    var name = ""
    match lexer.lex(ref raw) {
        case Err(_) { panic("invalid annotation span") }
        case Ok(tokens) {
            var i = 0
            while i < tokens.len() {
                const t = tokens.borrow(i)
                i += 1
                if t.kind == "Ref" && name == "" { mode = "ref"; continue }
                if t.kind == "Mut" && mode == "ref" && name == "" { mode = "mut"; continue }
                if t.kind == "Less" && i < tokens.len() {
                    const next = tokens.borrow(i)
                    if next.kind == "At" {
                        while i < tokens.len() {
                            const item = tokens.borrow(i)
                            if item.kind == "Greater" { i += 1; break }
                            if item.kind == "Comma" && i + 1 < tokens.len() {
                                const arg = tokens.borrow(i + 1)
                                if arg.kind != "At" { name = "{name}<"; i += 1; break }
                            }
                            i += 1
                        }
                        continue
                    }
                }
                if t.kind == "At" { i += 1; continue }
                const piece = slice(ref data, t.start, t.end)
                if piece == "i64" { name = "{name}int"; continue }
                if piece == "f64" { name = "{name}number"; continue }
                name = "{name}{piece}"
            }
        }
    }
    return (name, mode)
}

declare build(source:ref string, syntax:ref List<parser.Node>, iterators:boolean):List<Node> {
    const data = bytes.from_utf8(ref source)
    var nodes = List<Node>.new()
    var roots = List<int>.new()
    var origins = List<int>.new()
    for i in 0..syntax.len() {
        const s = syntax.borrow(i)
        var reverse = List<int>.new()
        while roots.len() > 0 && origins.get(origins.len() - 1) >= s.first {
            reverse.push(roots.get(roots.len() - 1))
            roots.pop()
            origins.pop()
        }
        var children = List<int>.new()
        var j = reverse.len()
        while j > 0 {
            j -= 1
            children.push(reverse.get(j))
        }
        origins.push(s.first)
        if s.kind == "Group" {
            roots.push(children.get(0))
            continue
        }
        var kind = s.kind.clone()
        var text = ""
        var mode = ""
        if kind == "ForInclusive" { kind = "For"; mode = "inclusive" }
        if kind == "PublicMember" { kind = "Member"; mode = "pub" }
        if kind == "PublicMethod" { kind = "Method"; mode = "pub" }
        if kind == "TraitImpl" { kind = "Impl"; mode = "trait" }
        if kind == "Bound" { kind = "Id"; mode = "bound" }
        if kind == "Lifetime" { kind = "Id"; mode = "lifetime" }
        if kind == "TypeParam" || kind == "Type" {
            const raw = slice(ref data, s.start, s.end)
            const spec = annotation(ref raw)
            text = spec.0
            mode = spec.1
        }
        if kind == "Parameter" && children.len() == 1 {
            const raw = slice(ref data, s.start, s.end)
            const spec = annotation(ref raw)
            mode = spec.1
        }
        if kind == "Id" || kind == "Number" || kind == "Char" || kind == "Text" || kind == "Decimal" || kind == "Import" {
            text = slice(ref data, s.start, s.end)
        }
        if kind == "Interpolation" {
            var pos = s.start + 1
            if children.len() > 0 {
                const inner = nodes.borrow(children.get(0))
                pos = inner.end
            }
            while pos < s.end - 1 && data.get(pos) != 58 { pos += 1 }
            if pos < s.end - 1 { text = slice(ref data, pos + 1, s.end - 1) }
        }
        if kind == "Class" { mode = "class" }
        if kind == "Struct" || kind == "Class" { kind = "RecordDecl" }
        if kind == "Foreign" || kind == "Trait" || kind == "TraitBound" || kind == "Function" || kind == "Method" || kind == "Parameter" || kind == "Const" || kind == "Var" || kind == "Member" || kind == "RecordDecl" || kind == "Enum" || kind == "Variant" || kind == "Impl" {
            const id = nodes.borrow(children.get(0))
            text = id.text.clone()
        }
        if kind == "Impl" {
            for pos in 0..children.len() {
                const part = nodes.borrow(children.get(pos))
                if part.kind == "Id" && part.mode == "" { text = part.text.clone() }
            }
        }
        if iterators && kind == "For" && children.len() == 3 {
            const binding = children.get(0)
            const iterable = children.get(1)
            const body = children.get(2)
            var cursor = iterable
            var outer = List<int>.new()
            const expr = nodes.borrow(iterable)
            if expr.kind != "Id" {
                const name = "$cursor{i}"
                const id = synthetic(ref mut nodes, "Id", name.clone(), s.start, s.end, List<int>.new())
                outer.push(synthetic(ref mut nodes, "Var", name.clone(), s.start, s.end, [id, iterable]))
                cursor = synthetic(ref mut nodes, "Id", name, s.start, s.end, List<int>.new())
            }
            const next = synthetic(ref mut nodes, "Id", "next", s.start, s.end, List<int>.new())
            const field = synthetic(ref mut nodes, "Field", "", s.start, s.end, [cursor, next])
            const call = synthetic(ref mut nodes, "Call", "", s.start, s.end, [field])
            const some = synthetic(ref mut nodes, "Id", "Some", s.start, s.end, List<int>.new())
            const yes = synthetic(ref mut nodes, "Case", "", s.start, s.end, [some, binding, body])
            const none_id = synthetic(ref mut nodes, "Id", "None", s.start, s.end, List<int>.new())
            const stop = synthetic(ref mut nodes, "Break", "", s.start, s.end, List<int>.new())
            const done = synthetic(ref mut nodes, "Block", "", s.start, s.end, [stop])
            const no = synthetic(ref mut nodes, "Case", "", s.start, s.end, [none_id, done])
            const choose = synthetic(ref mut nodes, "Match", "", s.start, s.end, [call, yes, no])
            const block = synthetic(ref mut nodes, "Block", "", s.start, s.end, [choose])
            outer.push(synthetic(ref mut nodes, "Loop", "$iterator", s.start, s.end, [block]))
            children = outer
            kind = "Block"
        }
        roots.push(nodes.len())
        nodes.push(Node { global_name:""; file:""; kind:kind; text:text; mode:mode; start:s.start; end:s.end; children:children })
    }
    return nodes
}

declare pub lower(source:ref string):Result<List<Node>,parser.Diagnostic> {
    const syntax = parser.parse(ref source)?
    return Ok(build(ref source, ref syntax, false))
}

declare synthetic(nodes:ref mut List<Node>, kind:string, text:string, start:int, end:int, children:List<int>):int {
    const index = nodes.len()
    nodes.push(Node { global_name:""; file:""; kind:kind; text:text; mode:""; start:start; end:end; children:children })
    return index
}

-- Keep the syntax tree in source order for diagnostics and AST consumers.
-- Only semantic analysis needs the generated iterator control flow.
pub declare executable(source:ref string):Result<List<Node>,parser.Diagnostic> {
    const syntax = parser.parse(ref source)?
    return Ok(build(ref source, ref syntax, true))
}
