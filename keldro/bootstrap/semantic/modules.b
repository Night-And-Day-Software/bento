@bake(std.env)
@bake("../syntax/ast.b")
@bake("../syntax/lexer.b")
@bake("../syntax/parser.b")
@bake(std.bytes)
@bake(std.path)
@bake(std.fs)

struct Binding { pub name:string; pub target:string }
declare pair(name:string, target:string):Binding { return Binding { name:name; target:target } }
declare find(scope:ref List<Binding>, name:string):string {
    for i in 0..scope.len() {
        const b = scope.borrow(i)
        if b.name == name { return b.target.clone() }
    }
    return ""
}
declare valid_alias(name:ref string):boolean {
    const data = bytes.from_utf8(ref name)
    for i in 0..data.len() {
        const c = data.get(i)
        if c == 95 || (c >= 65 && c <= 90) || (c >= 97 && c <= 122) { continue }
        if i == 0 || c < 48 || c > 57 { return false }
    }
    return data.len() > 0
}
declare stem(file:ref string):string {
    const name = path.file_name(ref file)
    const raw = bytes.from_utf8(ref name)
    if path.extension(ref name) == "b" { return ast.slice(ref raw, 0, raw.len() - 2) }
    return name
}

-- The parser has already validated the directive. Keep punctuation and aliases
-- here because the syntax tree stores only the identifier and string leaves.
declare words(text:ref string):List<string> {
    const data = bytes.from_utf8(ref text)
    var out = List<string>.new()
    match lexer.lex(ref text) {
        case Ok(tokens) {
            for i in 0..tokens.len() {
                const t = tokens.borrow(i)
                if t.kind != "Sep" || data.get(t.start) == 59 { out.push(ast.slice(ref data, t.start, t.end)) }
            }
        }
        case Err(_) {}
    }
    return out
}

declare problem(site:ref ast.Node, message:string):parser.Diagnostic {
    return parser.Diagnostic { start:site.start; end:site.end; message:"{site.file}: {message}" }
}

struct Unit { pub file:string; pub done:boolean; pub exports:List<Binding> }
struct Loader {
    pub library:string
    pub units:List<Unit>
    pub nodes:List<ast.Node>
    pub roots:List<int>
}

-- Only bundled libraries can introduce compiler intrinsics. Ordinary
-- imports of the same file have a separate cache entry and namespace.
declare native_strings(name:ref string):boolean {
    return name == "bytes" || name == "env" || name == "fs" || name == "net" || name == "path" || name == "process"
}

declare supported(name:ref string):boolean {
    return native_strings(ref name) || name == "string" || name == "time" || name == "math" || name == "test" || name == "option" || name == "result" || name == "slice" || name == "collections" || name == "json"
}

-- Helpers share the importing library's private namespace. Parse each file
-- separately so its diagnostics keep the original byte offsets.
declare append_helper(nodes:ref mut List<ast.Node>, file:string, site:ref ast.Node):Result<boolean,parser.Diagnostic> {
    var source = ""
    match fs.read_to_string(ref file) {
        case Ok(text) { source = text }
        case Err(message) { return Err(problem(ref site, "{file}: {message}")) }
    }
    var parts = List<ast.Node>.new()
    match ast.executable(ref source) {
        case Ok(tree) { parts = tree }
        case Err(e) { return Err(parser.Diagnostic { start:e.start; end:e.end; message:"{file}: {e.message}" }) }
    }
    const offset = nodes.len() - 1
    var root = nodes.get(offset)
    nodes.pop()
    for i in 0..parts.len() {
        var part = parts.get(i)
        part.file = file.clone()
        for j in 0..part.children.len() {
            const id = part.children.get(j) + offset
            if part.kind == "Module" { root.children.push(id) } else { part.children.set(j, id) }
        }
        if part.kind != "Module" { nodes.push(part) }
    }
    nodes.push(root)
    return Ok(true)
}

impl Loader {
    declare bundled(ref mut self, name:string, site:ref ast.Node):Result<List<Binding>,parser.Diagnostic> {
        var items = List<Binding>.new()
        if name == "fmt" { items.push(pair("format", "$format")); items.push(pair("to_string", "$to_string")); return Ok(items) }
        if name == "io" { items.push(pair("println", "$println")); return Ok(items) }
        if name == "compile" { items.push(pair("prevent", "$prevent")); return Ok(items) }
        if !supported(ref name) { return Err(problem(ref site, "unsupported standard module '{name}'")) }
        const leaf = "{name}.b"
        const file = path.join(ref self.library, ref leaf)
        if fs.kind(ref file) != 1 { return Err(problem(ref site, "missing bundled module {file}")) }
        return self.load(fs.canonical(ref file), ref site, name)
    }

    declare exports(ref mut self, from:ref string, name:string, quoted:boolean, site:ref ast.Node):Result<List<Binding>,parser.Diagnostic> {
        const dir = path.parent(ref from)
        var file = path.join(ref dir, ref name)
        const source = "{file}.b"
        if name == "" { return Err(problem(ref site, "empty import path")) }
        if (!quoted || (fs.kind(ref file) == 0 && path.extension(ref file) == "")) && fs.kind(ref source) == 1 {
            if fs.kind(ref file) == 2 { return Err(problem(ref site, "ambiguous module '{name}'")) }
            file = source
        } else {
            if fs.kind(ref file) != 2 && (!quoted || fs.kind(ref file) != 1) {
                if !quoted && name == "math" { return self.bundled("math", ref site) }
                return Err(problem(ref site, "module not found '{name}'"))
            }
        }
        if fs.kind(ref file) == 1 {
            if path.extension(ref file) != "b" { return Err(problem(ref site, "expected a Keldro .b file")) }
            return self.load(fs.canonical(ref file), ref site, "")
        }
        const members = fs.entries(ref file)
        var out = List<Binding>.new()
        var loaded = false
        for i in 0..members.len() {
            const leaf = members.get(i)
            if path.extension(ref leaf) != "b" { continue }
            const member = path.join(ref file, ref leaf)
            if fs.kind(ref member) != 1 { continue }
            const full = fs.canonical(ref member)
            if full == from { continue }
            loaded = true
            const prefix = stem(ref member)
            const items = self.load(full, ref site, "")?
            for j in 0..items.len() {
                const item = items.borrow(j)
                out.push(pair("{prefix}.{item.name}", item.target.clone()))
                var unique = true
                for k in 0..out.len() {
                    const old = out.borrow(k)
                    if old.name == item.name {
                        out.set(k, pair(item.name.clone(), "!"))
                        unique = false
                        break
                    }
                }
                if unique { out.push(items.get(j)) }
            }
        }
        if !loaded { return Err(problem(ref site, "empty module folder '{name}'")) }
        return Ok(out)
    }

    declare bind_import(ref mut self, from:ref string, site:ref ast.Node, scope:ref mut List<Binding>):Result<boolean,parser.Diagnostic> {
        const parts = words(ref site.text)
        var i = 2
        const first = parts.get(i)
        const raw = bytes.from_utf8(ref first)
        const quoted = raw.get(0) == 34
        var name = first.clone()
        if quoted { name = ast.slice(ref raw, 1, raw.len() - 1) }
        i += 1
        while parts.get(i) == "." && parts.get(i + 1) != "{{" {
            const next = parts.get(i + 1)
            if i == 3 && (name == "local" || name == "std") { name = next } else { name = "{name}/{next}" }
            i += 2
        }
        var items = List<Binding>.new()
        if first == "std" {
            items = self.bundled(name.clone(), ref site)?
        } else {
            if first == "pkg" { return Err(problem(ref site, "package imports require the Rust driver")) }
            items = self.exports(ref from, name.clone(), quoted, ref site)?
        }
        if parts.get(i) == "." {
            i += 2
            while parts.get(i) != "}}" {
                const symbol = parts.get(i)
                i += 1
                var alias = symbol.clone()
                if parts.get(i) == "as" { alias = parts.get(i + 1); i += 2 }
                const target = find(ref items, symbol.clone())
                if target == "" { return Err(problem(ref site, "unknown or private export '{symbol}'")) }
                if target == "!" { return Err(problem(ref site, "ambiguous export '{symbol}'")) }
                if find(ref scope, alias.clone()) != "" { return Err(problem(ref site, "duplicate binding '{alias}'")) }
                scope.push(pair(alias, target))
                if parts.get(i) == "," { i += 1 }
            }
        } else {
            var alias = stem(ref name)
            if parts.get(i) == "as" { alias = parts.get(i + 1) }
            if !valid_alias(ref alias) { return Err(problem(ref site, "use 'as' to give this path a valid module name")) }
            if find(ref scope, alias.clone()) != "" { return Err(problem(ref site, "duplicate binding '{alias}'")) }
            scope.push(pair(alias.clone(), "@"))
            for n in 0..items.len() {
                const item = items.borrow(n)
                scope.push(pair("{alias}.{item.name}", item.target.clone()))
            }
        }
        return Ok(true)
    }

    pub declare load(ref mut self, file:string, site:ref ast.Node, bundle:string):Result<List<Binding>,parser.Diagnostic> {
        if file == "" { return Err(problem(ref site, "cannot canonicalize module path")) }
        const identity = "{bundle}:{file}"
        for n in 0..self.units.len() {
            const unit = self.units.borrow(n)
            if unit.file == identity {
                if !unit.done { return Err(problem(ref site, "import cycle through {file}")) }
                return Ok(unit.exports.clone())
            }
        }
        const id = self.units.len()
        self.units.push(Unit { file:identity.clone(); done:false; exports:List<Binding>.new() })
        var source = ""
        match fs.read_to_string(ref file) {
            case Ok(text) { source = text }
            case Err(message) { return Err(problem(ref site, message)) }
        }
        var nodes = List<ast.Node>.new()
        match ast.executable(ref source) {
            case Ok(tree) { nodes = tree }
            case Err(e) { return Err(parser.Diagnostic { start:e.start; end:e.end; message:"{file}: {e.message}" }) }
        }
        for n in 0..nodes.len() {
            var item = nodes.get(n)
            item.file = file.clone()
            nodes.set(n, item)
        }
        if bundle == "net" || bundle == "bytes" || bundle == "fs" {
            const copy = "byte_copy.b"
            append_helper(ref mut nodes, path.join(ref self.library, ref copy), ref site)?
        }
        if bundle == "net" || bundle == "bytes" || bundle == "fs" || bundle == "env" {
            const valid = "valid_text.b"
            append_helper(ref mut nodes, path.join(ref self.library, ref valid), ref site)?
        }
        const root = nodes.get(nodes.len() - 1)
        if id == 0 {
            var imports = false
            if root.children.len() > 0 {
                const first = nodes.borrow(root.children.get(0))
                imports = first.kind == "Import"
            }
            if !imports { self.nodes = nodes; return Ok(List<Binding>.new()) }
        }
        const data = bytes.from_utf8(ref source)
        var scope = List<Binding>.new()
        if bundle == "slice" { scope.push(pair("array_len", "$array_len")) }
        if bundle == "collections" { scope.push(pair("key_hash", "$key_hash")) }
        const native = native_strings(ref bundle)
        if native || bundle == "string" {
            scope.push(pair("byte_count", "$byte_count"))
            scope.push(pair("join_strings", "$join_strings"))
        }
        if native {
            scope.push(pair("string_data", "$string_data"))
            scope.push(pair("take_utf8", "$take_utf8"))
        }
        var public = List<Binding>.new()
        for n in 0..root.children.len() {
            const item = nodes.get(root.children.get(n))
            if item.kind == "Import" {
                self.bind_import(ref file, ref item, ref mut scope)?
                continue
            }
            if item.kind == "Impl" || item.kind == "Test" { continue }
            const name = item.text.clone()
            if find(ref scope, name.clone()) != "" { return Err(problem(ref item, "duplicate declaration '{name}'")) }
            var target = name.clone()
            if id != 0 || self.units.len() > 1 { target = "M{id}${name}" }
            scope.push(pair(name.clone(), target.clone()))
            if item.file != file { continue }
            const ident = nodes.borrow(item.children.get(0))
            const header = ast.slice(ref data, item.start, ident.start)
            const tokens = words(ref header)
            for k in 0..tokens.len() {
                if tokens.get(k) == "pub" { public.push(pair(name.clone(), target.clone())) }
            }
        }
        link(ref mut nodes, ref scope)?
        const offset = self.nodes.len()
        for n in 0..root.children.len() {
            const idx = root.children.get(n)
            const item = nodes.borrow(idx)
            if item.kind != "Import" { self.roots.push(offset + idx) }
        }
        for n in 0..nodes.len() {
            var node = nodes.get(n)
            for j in 0..node.children.len() {
                const child = node.children.get(j)
                node.children.set(j, child + offset)
            }
            if bundle == "slice" && node.kind == "Function" {
                const id_node = nodes.borrow(node.children.get(0) - offset)
                const method = id_node.text.clone()
                if method == "view" || method == "iter" || method == "view_mut" || method == "iter_mut" {
                    node.global_name = find(ref scope, "array_{method}")
                }
            }
            if node.kind == "Module" {
                if id == 0 { node.children = self.roots.clone() } else { node.kind = "Source" }
            }
            self.nodes.push(node)
        }
        self.units.set(id, Unit { file:identity; done:true; exports:public.clone() })
        return Ok(public)
    }
}

declare resolve_type(text:ref string, scope:ref List<Binding>):string {
    const parts = words(ref text)
    var out = ""
    var i = 0
    while i < parts.len() {
        var name = parts.get(i)
        i += 1
        while i + 1 < parts.len() && parts.get(i) == "." {
            const next = parts.get(i + 1)
            name = "{name}.{next}"
            i += 2
        }
        const target = find(ref scope, name.clone())
        if target != "" && target != "@" { name = target }
        out = "{out}{name}"
    }
    return out
}

-- Collapse namespace paths before type checking. Leave ordinary receiver
-- fields and local identifiers alone. Only global positions use the scope.
declare link(nodes:ref mut List<ast.Node>, scope:ref List<Binding>):Result<boolean,parser.Diagnostic> {
    var paths = List<string>.new()
    for i in 0..nodes.len() {
        var node = nodes.get(i)
        const k = node.kind.clone()
        var key = ""
        if k == "Id" {
            key = node.text.clone()
            -- Keep the lexical spelling for shadowing. Bare function
            -- values consult this fallback after local lookup.
            node.global_name = find(ref scope, key.clone())
        }
        if k == "Str" { key = "string" }
        if k == "ResultValue" { key = "result" }
        if k == "Field" {
            const base = paths.get(node.children.get(0))
            const member = paths.get(node.children.get(1))
            key = "{base}.{member}"
            const target = find(ref scope, key.clone())
            if target == "!" { return Err(problem(ref node, "ambiguous export '{key}'")) }
            if target != "" {
                node.kind = "Id"
                node.text = target
                node.children = List<int>.new()
            } else {
                if find(ref scope, base.clone()) == "@" && !(base == "string" && member == "new") {
                    var prefix = false
                    for j in 0..scope.len() {
                        const b = scope.borrow(j)
                        const data = bytes.from_utf8(ref b.name)
                        const key_bytes = bytes.from_utf8(ref key)
                        const size = key_bytes.len()
                        if data.len() > size && data.get(size) == 46 && ast.slice(ref data, 0, size) == key { prefix = true }
                    }
                    if !prefix { return Err(problem(ref node, "unknown or private export '{key}'")) }
                }
            }
        }
        paths.push(key)
        if k == "Type" { node.text = resolve_type(ref node.text, ref scope) }
        if k == "Foreign" || k == "Function" || k == "RecordDecl" || k == "Enum" || k == "Trait" || k == "Impl" || k == "TraitBound" {
            const target = find(ref scope, node.text.clone())
            if target != "" { node.text = target }
        }
        if (k == "Call" || k == "Record" || k == "Apply" || k == "Impl") && node.children.len() > 0 {
            const idx = node.children.get(0)
            var base = nodes.get(idx)
            if base.kind == "Id" {
                const target = find(ref scope, base.text.clone())
                if target != "" && target != "@" { base.text = target; nodes.set(idx, base) }
            }
        }
        nodes.set(i, node)
    }
    return Ok(true)
}

pub declare load(file:ref string):Result<List<ast.Node>,parser.Diagnostic> {
    var library = "libraries/std"
    const key = "KELDRO_STDLIB"
    match env.get(ref key) {
        case Some(dir) { library = dir }
        case None { if fs.kind(ref library) != 2 { library = "keldro/libraries/std" } }
    }
    var loader = Loader { library:library; units:List<Unit>.new(); nodes:List<ast.Node>.new(); roots:List<int>.new() }
    const site = ast.Node { global_name:""; file:file.clone(); kind:"Module"; text:""; mode:""; start:0; end:0; children:List<int>.new() }
    if fs.kind(ref file) != 1 { return Err(problem(ref site, "source file not found")) }
    loader.load(fs.canonical(ref file), ref site, "")?
    return Ok(loader.nodes)
}
