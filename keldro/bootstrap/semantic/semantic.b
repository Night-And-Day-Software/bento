@bake(ffi)
@bake(modules)
@bake(traits)
@bake(container)
@bake("../syntax/ast.b")
@bake("../syntax/parser.b")
@bake(std.bytes)

-- Each signature selects from its own set of function and closure bodies.
pub struct Target {
    pub signature:string
    pub body:int
}

pub struct Module {
    pub dispatch:List<Target>
    pub destructors:List<int>
    pub captures:List<int>
    -- types, targets and modes use node indices. A target of -1 means
    -- there is no source declaration (including built-in operations).
    pub nodes:List<ast.Node>
    pub types:List<string>
    pub targets:List<int>
    pub modes:List<string>
}

struct Symbol {
    pub name:string
    pub node:int
}

struct Instance {
    pub template:int
    pub node:int
    pub owner:string
    pub level:int
}

struct Frame {
    pub node:int
    pub first:int
    pub mutable:boolean
}

struct Checker {
    pub dispatch:List<Target>
    pub captures:List<int>
    pub frames:List<Frame>
    pub parents:List<int>
    pub claims:List<traits.Claim>
    pub instances:List<Instance>
    pub level:int
    pub nodes:List<ast.Node>
    pub types:List<string>
    pub targets:List<int>
    pub modes:List<string>
    pub symbols:List<Symbol>
    pub locals:List<Symbol>
    pub ready:List<boolean>
    pub initialized_fields:List<string>
    pub scope:int
    pub owner:string
    pub returns:string
    pub return_mode:string
    pub depth:int
    pub loops:int
    pub unsafe_block:boolean
    pub in_contract:boolean
    pub problem:int
    pub message:string
}

pub declare closure_type(name:ref string):boolean {
    const raw = bytes.from_utf8(ref name)
    return raw.len() >= 8 && ast.slice(ref raw, 0, 8) == "$closure"
}

declare integer(t:ref string):boolean {
    return t == "int" || t == "i8" || t == "i16" || t == "i32" || t == "i128" || t == "u8" || t == "u16" || t == "u32" || t == "u64" || t == "u128" || t == "usize" || t == "isize"
}
pub declare numeric(t:ref string):boolean {
    return integer(ref t) || t == "number" || t == "f32"
}
-- The lexer has already bounded the magnitude to u128. Check the target
-- width before applying the sign, including each signed minimum.
declare fits(digits:ref string, ty:ref string, negative:boolean):boolean {
    if !integer(ref ty) { return true }
    const raw = bytes.from_utf8(ref digits)
    var value:u128 = 0
    for i in 0..raw.len() { value = value * 10 + (raw.get(i) - 48) as u128 }
    const unsigned = ty == "u8" || ty == "u16" || ty == "u32" || ty == "u64" || ty == "usize" || ty == "u128"
    if unsigned && negative { return false }
    if ty == "u128" { return true }
    var width = 64
    if ty == "u8" || ty == "i8" { width = 8 }
    if ty == "u16" || ty == "i16" { width = 16 }
    if ty == "u32" || ty == "i32" { width = 32 }
    if ty == "i128" { width = 128 }
    if !unsigned { width -= 1 }
    var bound:u128 = 1
    for i in 0..width { bound *= 2 }
    return value < bound || (negative && value == bound)
}

declare lookup(table:ref List<Symbol>, name:ref string):int {
    var i = table.len()
    while i > 0 {
        i -= 1
        const symbol = table.borrow(i)
        if symbol.name == name { return symbol.node }
    }
    return -1
}

impl Checker {
    declare abi_type(ref self, ty:string, records:boolean):boolean {
        if ffi.scalar(ty.clone()) { return true }
        if !records { return false }
        const decl = self.global(ty.clone())
        if self.kind(decl) != "RecordDecl" || self.global("{ty}.drop") >= 0 { return false }
        var fields = 0
        for j in 1..self.count(decl) {
            const id = self.child(decl, j)
            const field = self.nodes.borrow(id)
            if field.kind != "Member" { continue }
            if field.mode != "pub" || self.modes.get(id) != "" || !ffi.scalar(self.types.get(id)) { return false }
            fields += 1
        }
        return fields > 0
    }

    declare abi_signature(ref mut self, decl:int, site:int, foreign:boolean) {
        const symbol = self.text(self.child(decl, 0))
        var reason = "unsupported C callback signature"
        if foreign {
            reason = "unsupported C ABI type"
            if !ffi.symbol(ref symbol) { self.fail(decl, "invalid C declaration or reserved symbol"); return }
        }
        var count = 0
        for j in 1..self.count(decl) {
            const id = self.child(decl, j)
            const k = self.kind(id)
            if k == "Number" && foreign {
                const digits = self.text(id)
                if !ffi.variadic(ref digits, count) { self.fail(id, "variadic requires fixed and trailing arguments") }
                self.mark(id, "usize")
                continue
            }
            if k != "Parameter" && k != "Type" { continue }
            if k == "Parameter" {
                count += 1
                if foreign {
                    for n in 1..j {
                        const prior = self.child(decl, n)
                        if self.kind(prior) == "Parameter" && self.text(prior) == self.text(id) { self.fail(id, "duplicate C parameter"); return }
                    }
                }
            }
            const ty = self.types.get(id)
            if k == "Type" && ty == "void" && self.modes.get(id) == "" { continue }
            if self.modes.get(id) != "" || !self.abi_type(ty, foreign) {
                if foreign { self.fail(id, reason) } else { self.fail(site, reason) }
                return
            }
        }
    }

    declare raw_address(ref mut self, site:int, address:int):string {
        if !self.unsafe_block { self.fail(site, "raw pointer access requires an unsafe block"); return "" }
        const ty = self.expr(address, "")
        if !ffi.pointer(ty.clone()) || self.kind(address) == "Unary.Ref" || self.kind(address) == "Unary.Mut" {
            self.fail(address, "expected a raw pointer")
        }
        return ty
    }

    declare callback(ref mut self, i:int):string {
        if !self.unsafe_block { self.fail(i, "C callback requires an unsafe block"); return "" }
        const arg = self.child(i, 1)
        if self.count(i) != 2 || self.kind(arg) != "Id" { self.fail(i, "expected a named callback function"); return "" }
        const name = self.text(arg)
        const node = self.nodes.borrow(arg)
        var target = self.global(name.clone())
        if target < 0 && node.global_name != "" { target = self.global(node.global_name.clone()) }
        if self.local(name.clone()) >= 0 || self.kind(target) != "Function" || self.arity(target) != 0 || self.text(self.child(target, 0)) == "main" {
            self.fail(arg, "unsupported C callback signature")
            return ""
        }
        self.abi_signature(target, arg, false)
        self.link(arg, target)
        self.targets.set(i, target)
        return "usize"
    }

    -- Resolve across every intervening receiver. An inner initializer
    -- reads the outer slot, never the original local behind that slot.
    declare capture(ref mut self, site:int, source:int):int {
        var current = source
        for j in 0..self.frames.len() {
            const frame = self.frames.get(j)
            var outside = false
            for pos in 0..frame.first {
                const local = self.locals.borrow(pos)
                if local.node == source { outside = true; break }
            }
            if !outside { continue }
            const owner = frame.node
            const name = self.text(site)
            const key = "$slot{owner}.{name}"
            const known = self.global(key.clone())
            if known >= 0 { current = known; continue }
            var mode = ""
            var origin = site
            for pos in 0..self.count(owner) {
                const item = self.child(owner, pos)
                const k = self.kind(item)
                if k != "SharedCapture" && k != "ExclusiveCapture" { continue }
                if self.text(self.child(item, 0)) != name { continue }
                if mode != "" { self.fail(item, "duplicate closure capture"); return current }
                origin = item
                mode = "ref"
                if k == "ExclusiveCapture" { mode = "mut" }
                self.link(item, current)
            }
            if mode == "mut" && !frame.mutable { self.fail(origin, "mutable capture requires a var closure") }
            if mode == "mut" && !self.mutable_binding(current) { self.fail(origin, "mutable capture requires a mutable source") }
            if !self.ready.get(source) { self.fail(site, "uninitialized capture '{name}'") }
            var slot = self.nodes.get(origin)
            slot.kind = "Capture"
            slot.text = name.clone()
            slot.mode = mode.clone()
            slot.children = List<int>.new()
            slot.children.push(owner)
            const id = self.nodes.len()
            const ty = self.types.get(current)
            self.captures.push(id)
            self.nodes.push(slot)
            self.types.push(ty)
            self.targets.push(current)
            self.parents.push(owner)
            while self.ready.len() <= id { self.ready.push(true) }
            var access = "ref"
            if frame.mutable && mode != "ref" { access = "mut" }
            self.modes.push(access)
            self.symbols.push(Symbol { name:key; node:id })
            current = id
        }
        return current
    }

    declare mutable_binding(ref self, decl:int):boolean {
        const mode = self.modes.get(decl)
        return mode == "mut" || (self.kind(decl) == "Var" && mode != "ref")
    }

    declare callable(ref mut self, i:int, mutable:boolean):string {
        var parts = List<string>.new()
        const local = self.kind(i) == "Closure"
        for j in 0..self.count(i) {
            const p = self.child(i, j)
            if self.kind(p) != "Parameter" { continue }
            if !local && self.modes.get(p) != "" { self.fail(p, "callable parameters must be owned") }
            parts.push(container.key(self.types.get(p), self.modes.get(p)))
        }
        if !local && self.modes.get(i) != "" { self.fail(i, "callable result must be owned") }
        parts.push(container.key(self.types.get(i), self.modes.get(i)))
        if mutable { return container.apply("fnmut", ref parts) }
        return container.apply("fn", ref parts)
    }

    declare closure(ref mut self, i:int, mutable:boolean):string {
        const saved = self.locals.len()
        const returns = self.returns.clone()
        const mode = self.return_mode.clone()
        const loops = self.loops
        const outer_unsafe = self.unsafe_block
        self.unsafe_block = false
        self.frames.push(Frame { node:i; first:saved; mutable:mutable })
        self.loops = 0
        for j in 0..self.count(i) - 1 {
            const p = self.child(i, j)
            if self.kind(p) == "Parameter" {
                const name = self.text(p)
                if name == "self" { self.fail(p, "reserved closure parameter"); break }
                const spec = self.last(p)
                const ty = self.annotation(spec)
                if ty == "void" { self.fail(p, "void parameter") }
                const access = self.modes.get(spec)
                self.bind(name, p, ty, access, true)
            }
            if self.kind(p) == "Type" {
                const ty = self.annotation(p)
                self.returns = ty.clone()
                self.return_mode = self.modes.get(p)
                const access = self.return_mode.clone()
                self.modes.set(i, access)
                self.mark(i, ty)
            }
        }
        const signature = self.callable(i, mutable)
        const body = self.last(i)
        if self.kind(body) == "Block" {
            if !self.block(body) && self.returns != "void" { self.fail(i, "missing closure return") }
        } else {
            const expected = self.returns.clone()
            self.expect(body, expected)
            if self.return_mode != "" || self.kind(body) == "Unary.Ref" || self.kind(body) == "Unary.Mut" {
                if self.modes.get(body) != self.return_mode { self.fail(body, "reference return mismatch") }
            }
        }
        for j in 0..self.count(i) {
            const p = self.child(i, j)
            if (self.kind(p) == "SharedCapture" || self.kind(p) == "ExclusiveCapture") && self.targets.get(p) < 0 {
                self.fail(p, "expected a captured local")
            }
        }
        self.frames.pop()
        self.leave(saved)
        self.returns = returns
        self.return_mode = mode
        self.loops = loops
        self.unsafe_block = outer_unsafe
        var node = self.nodes.get(i)
        node.mode = self.modes.get(i)
        self.modes.set(i, "")
        node.text = signature
        self.nodes.set(i, node)
        self.define("$closure{i}", i)
        return self.mark(i, "$closure{i}")
    }

    -- A signature owns a closed set of named bodies and environments.
    -- Its target index is stable across repeated conversions.
    declare register_target(ref mut self, signature:string, body:int) {
        for j in 0..self.dispatch.len() {
            const t = self.dispatch.borrow(j)
            if t.body == body && t.signature == signature { return }
        }
        self.dispatch.push(Target { signature:signature; body:body })
    }

    -- Check the completed dispatch table so a later conversion cannot
    -- introduce an indirect cycle through another inline environment.
    declare environment(ref mut self, site:int, signature:string) {
        var pending = List<string>.new()
        pending.push(self.types.get(site))
        var pos = 0
        while pos < pending.len() {
            const ty = pending.get(pos)
            var seen = false
            for j in 0..pos { if pending.get(j) == ty { seen = true; break } }
            pos += 1
            if seen { continue }
            if ty == signature { self.fail(site, "recursive callable layout"); return }
            if pos > self.nodes.len() + 128 { self.fail(site, "unbounded callable layout"); return }
            const family = container.family(ty.clone())
            if family == "fn" || family == "fnmut" {
                for j in 0..self.dispatch.len() {
                    const t = self.dispatch.borrow(j)
                    if t.signature == ty && self.kind(t.body) == "Closure" { pending.push(self.types.get(t.body)) }
                }
                continue
            }
            var base = family.clone()
            if base == "" { base = ty.clone() }
            const decl = self.global(base.clone())
            if self.kind(decl) == "Closure" {
                for j in 0..self.captures.len() {
                    const id = self.captures.get(j)
                    if self.parents.get(id) != decl { continue }
                    const slot = self.nodes.borrow(id)
                    if slot.mode != "" { self.fail(id, "borrowed closure cannot become a function value"); return }
                    pending.push(self.types.get(id))
                }
                continue
            }
            if self.kind(decl) == "RecordDecl" {
                if self.kind(self.global("{base}.drop")) == "Method" { self.fail(site, "callable capture has a destructor"); return }
                const params = self.params(decl)
                const args = container.arguments(ty.clone(), params.len())
                for j in 1..self.count(decl) {
                    const field = self.child(decl, j)
                    if self.kind(field) != "Member" { continue }
                    if self.modes.get(field) != "" { self.fail(site, "borrowed callable environment"); return }
                    pending.push(container.substitute(self.types.get(field), ref params, ref args))
                }
                continue
            }
            if family != "" {
                var j = 1
                loop {
                    const item = container.slot(ty.clone(), j)
                    if item.0 == "" { break }
                    if item.1 != "" { self.fail(site, "borrowed callable environment"); return }
                    pending.push(item.0)
                    j += 1
                }
            }
        }
    }

    declare validate_dispatch(ref mut self) {
        for j in 0..self.dispatch.len() {
            const target = self.dispatch.get(j)
            if self.kind(target.body) != "Closure" { continue }
            for k in 0..self.captures.len() {
                const id = self.captures.get(k)
                if self.parents.get(id) != target.body { continue }
                const slot = self.nodes.borrow(id)
                if slot.mode != "" { self.fail(id, "borrowed closure cannot become a function value"); return }
                self.environment(id, target.signature.clone())
                if self.problem >= 0 { return }
            }
        }
    }

    declare coerce(ref mut self, site:int, actual:string, expected:string):string {
        const family = container.family(expected.clone())
        const target = self.targets.get(site)
        const named = self.kind(site) == "Id" && self.kind(target) == "Function"
        if family != "fn" && family != "fnmut" {
            if named { self.register_target(actual.clone(), target) }
            return actual
        }
        const decl = self.global(actual.clone())
        const closure = self.kind(decl) == "Closure"
        if !closure && !named { return actual }
        var body = target
        var sig = actual.clone()
        if closure {
            body = decl
            sig = self.text(decl)
        }
        if family == "fnmut" && container.family(sig.clone()) == "fn" {
            var parts = List<string>.new()
            loop {
                const part = container.slot(sig.clone(), parts.len() + 1)
                if part.0 == "" { break }
                parts.push(part.0)
            }
            sig = container.apply("fnmut", ref parts)
        }
        if sig != expected { self.fail(site, "function signature mismatch: expected {expected}, found {sig}") }
        self.register_target(expected.clone(), body)
        return expected
    }

    declare indirect_call(ref mut self, i:int, callee:int):string {
        var sig = self.resolve(callee, true)
        const decl = self.global(sig.clone())
        if self.kind(decl) == "Closure" { sig = self.text(decl) }
        const family = container.family(sig.clone())
        if family != "fn" && family != "fnmut" { self.fail(callee, "binding is not callable"); return "" }
        if family == "fnmut" && !self.writable(callee) { self.fail(callee, "mutable callable requires a mutable binding") }
        const binding = self.targets.get(callee)
        self.targets.set(i, binding)
        var call = self.nodes.get(i)
        call.mode = family
        self.nodes.set(i, call)
        const size = self.count(i)
        for j in 1..size {
            const part = container.slot(sig.clone(), j)
            const arg = self.child(i, j)
            if part.0 == "" { self.fail(i, "wrong callable argument count"); return "" }
            self.expect(arg, part.0)
            var passed = ""
            if self.kind(arg) == "Unary.Ref" { passed = "ref" }
            if self.kind(arg) == "Unary.Mut" { passed = "mut" }
            if passed != part.1 { self.fail(arg, "callable argument reference mismatch") }
        }
        const output = container.slot(sig.clone(), size)
        const extra = container.slot(sig, size + 1)
        if output.0 == "" || extra.0 != "" { self.fail(i, "wrong callable argument count") }
        self.modes.set(i, output.1)
        return output.0
    }

    declare kind(ref self, i:int):string {
        if i < 0 { return "" }
        const node = self.nodes.borrow(i)
        return node.kind.clone()
    }
    declare text(ref self, i:int):string {
        if i < 0 { return "" }
        const node = self.nodes.borrow(i)
        return node.text.clone()
    }
    declare count(ref self, i:int):int {
        if i < 0 { return 0 }
        const node = self.nodes.borrow(i)
        return node.children.len()
    }
    declare child(ref self, i:int, j:int):int {
        if i < 0 { return -1 }
        const node = self.nodes.borrow(i)
        if j < 0 || j >= node.children.len() { return -1 }
        return node.children.get(j)
    }
    declare last(ref self, i:int):int { return self.child(i, self.count(i) - 1) }
    declare global(ref self, name:string):int { return lookup(ref self.symbols, ref name) }
    declare local(ref self, name:string):int { return lookup(ref self.locals, ref name) }
    declare fail(ref mut self, i:int, message:string) {
        if self.problem >= 0 { return }
        self.problem = i
        self.message = message
    }
    declare mark(ref mut self, i:int, ty:string):string {
        self.types.set(i, ty.clone())
        return ty
    }
    declare link(ref mut self, i:int, decl:int) {
        self.targets.set(i, decl)
        const saved_types = self.types.get(decl)
        self.types.set(i, saved_types)
        const saved_modes = self.modes.get(decl)
        self.modes.set(i, saved_modes)
    }
    declare define(ref mut self, name:string, i:int) {
        if self.global(name.clone()) >= 0 { self.fail(i, "duplicate declaration '{name}'"); return }
        self.symbols.push(Symbol { name:name; node:i })
        self.targets.set(i, i)
    }
    declare bind(ref mut self, name:string, i:int, ty:string, mode:string, initialized:boolean) {
        var first = 0
        if self.frames.len() > 0 {
            const frame = self.frames.borrow(self.frames.len() - 1)
            first = frame.first
        }
        for pos in first..self.locals.len() {
            const local = self.locals.borrow(pos)
            if local.name == name { self.fail(i, "duplicate binding '{name}'"); return }
        }
        self.locals.push(Symbol { name:name; node:i })
        self.targets.set(i, i)
        self.types.set(i, ty)
        self.modes.set(i, mode)
        while self.ready.len() <= i { self.ready.push(false) }
        self.ready.set(i, initialized)
        if self.kind(i) != "Id" {
            const id = self.child(i, 0)
            self.link(id, i)
        }
    }
    declare leave(ref mut self, saved:int) {
        while self.locals.len() > saved { self.locals.pop() }
    }
    declare register(ref mut self, root:int) {
        for j in 0..self.count(root) {
            const i = self.child(root, j)
            const k = self.kind(i)
            const name = self.text(i)
            if k == "Function" || k == "Foreign" || k == "RecordDecl" || k == "Enum" || k == "Trait" {
                const symbol = self.text(self.child(i, 0))
                if (k == "Function" || k == "Foreign") && (symbol == "ptr_offset" || symbol == "c_callback") {
                    self.fail(i, "reserved built-in function name")
                    return
                }
                self.define(name, i)
                continue
            }
            if k == "Import" {
                const module_name = self.text(self.child(i, 1))
                if self.text(self.child(i, 0)) != "std" || module_name != "io" || self.count(i) > 3 {
                    self.fail(i, "unsupported import '{name}'")
                    return
                }
                const alias = self.text(self.last(i))
                self.define(alias, i)
                self.mark(i, "std.io")
                continue
            }
            if k != "Impl" && k != "Test" { self.fail(i, "unsupported declaration {k}"); return }
        }
    }
    declare origin(ref self, i:int):int {
        if i < 0 { return -1 }
        const parent = self.parents.get(i)
        if parent >= 0 { return parent }
        return i
    }
    declare bounds(ref mut self, decl:int, args:ref List<string>, site:int) {
        const root = self.origin(decl)
        var pos = 0
        for j in 1..self.count(root) {
            const id = self.child(root, j)
            if self.kind(id) != "TypeParam" { continue }
            if pos >= args.len() { self.fail(site, "missing type arguments"); return }
            const ty = args.get(pos)
            pos += 1
            const bound = self.child(root, j + 1)
            if self.kind(bound) != "TraitBound" { continue }
            const name = self.text(bound)
            if !traits.implements(ref self.nodes, ref self.claims, ty.clone(), name.clone()) {
                self.fail(site, "'{ty}' does not implement trait '{name}'")
                return
            }
        }
    }
    declare explicit_args(ref mut self, apply:int, size:int):List<string> {
        var args = List<string>.new()
        for j in 1..self.count(apply) {
            const spec = self.child(apply, j)
            if self.kind(spec) != "Type" { continue }
            const ty = self.annotation(spec)
            args.push(ty)
        }
        if args.len() != size { self.fail(apply, "expected {size} type arguments") }
        return args
    }
    -- Clone a contiguous postorder subtree. Every instance owns its type,
    -- declaration and readiness slots, but keeps the original byte spans.
    declare specialize(ref mut self, decl:int, args:ref List<string>, site:int):int {
        if args.len() == 0 || self.problem >= 0 { return decl }
        const key = container.apply("#{decl}", ref args)
        const cached = self.global(key.clone())
        if cached >= 0 { return cached }
        self.bounds(decl, ref args, site)
        if self.problem >= 0 { return decl }
        const raw_key = bytes.from_utf8(ref key)
        if raw_key.len() > 16384 { self.fail(site, "generic specialization type too large"); return decl }
        if self.level >= 64 { self.fail(site, "generic specialization depth exceeded"); return decl }
        const names = self.params(decl)
        const parent = self.parents.get(decl)
        const data = self.kind(decl) == "RecordDecl" || self.kind(decl) == "Enum"
        var owner = ""
        if data { owner = container.apply(self.text(decl), ref args) }
        if parent >= 0 { owner = container.apply(self.text(parent), ref args) }
        var first = decl
        while self.count(first) > 0 { first = self.child(first, 0) }
        const offset = self.nodes.len() - first
        for j in first..decl + 1 {
            var node = self.nodes.get(j)
            for k in 0..node.children.len() {
                const index = node.children.get(k)
                node.children.set(k, index + offset)
            }
            if data && node.kind == "Method" { node.kind = "Template" }
            if node.kind == "TypeParam" { node.kind = "InstanceParam" }
            var marker = -1
            if node.kind == "Type" {
                const pos = container.position(ref names, node.text.clone())
                if pos >= 0 { node.text = args.get(pos); marker = -2 }
                if pos < 0 { node.text = container.substitute(node.text.clone(), ref names, ref args) }
            }
            if j == decl { node.text = container.apply(node.text.clone(), ref args) }
            self.nodes.push(node)
            const old = self.types.get(j)
            var ty = container.substitute(old, ref names, ref args)
            if parent >= 0 && ty == self.text(parent) { ty = owner.clone() }
            if data && ty == self.text(decl) { ty = owner.clone() }
            self.types.push(ty)
            const mode = self.modes.get(j)
            self.modes.push(mode)
            var link = self.targets.get(j)
            if link >= first && link <= decl { link += offset }
            self.targets.push(link)
            self.parents.push(marker)
            self.ready.push(false)
        }
        const id = decl + offset
        -- Cache before visiting the body so recursive calls reuse this id.
        self.define(key, id)
        self.instances.push(Instance { template:decl; node:id; owner:owner; level:self.level + 1 })
        return id
    }
    -- Materialize concrete types reached through signatures as well as
    -- constructors. Nested fields enqueue further layouts in the same cache.
    declare layout(ref mut self, spec:int) {
        const ty = self.types.get(spec)
        const base = container.family(ty.clone())
        if base == "" { return }
        if base == "(" || base == "[" {
            if self.parents.get(spec) != -2 { self.shape(spec, ty) }
            return
        }
        const decl = self.global(base)
        if self.kind(decl) != "RecordDecl" && self.kind(decl) != "Enum" { return }
        const args = container.arguments(ty, self.arity(decl))
        const concrete = self.specialize(decl, ref args, spec)
        self.targets.set(spec, concrete)
    }
    declare layouts(ref mut self, i:int) {
        for j in 1..self.count(i) {
            const node = self.child(i, j)
            const k = self.kind(node)
            if k == "Type" { self.layout(node) }
            if k == "Parameter" || k == "Member" {
                const spec = self.child(node, 1)
                if spec >= 0 { self.layout(spec) }
            }
            if k == "Variant" { self.layouts(node) }
        }
    }
    declare arity(ref self, item:int):int {
        const list = self.params(item)
        return list.len()
    }
    declare params(ref self, item:int):List<string> {
        const decl = self.origin(item)
        var names = List<string>.new()
        for j in 0..self.count(decl) {
            const node = self.child(decl, j)
            if self.kind(node) == "TypeParam" { names.push(self.text(node)) }
        }
        return names
    }
    declare annotation(ref mut self, i:int):string {
        if i < 0 { return "void" }
        var name = self.text(i)
        const node = self.nodes.borrow(i)
        self.modes.set(i, node.mode.clone())
        if self.parents.get(i) == -2 { return self.mark(i, name) }
        if name == "cstr" { return self.mark(i, "$ptrconst<u8>") }
        const raw_name = bytes.from_utf8(ref name)
        if raw_name.len() > 7 && ast.slice(ref raw_name, 0, 4) == "ptr<" {
            const spec = self.last(i)
            const inner = self.annotation(spec)
            if self.modes.get(spec) != "" || (!numeric(ref inner) && !ffi.pointer(inner.clone())) {
                self.fail(spec, "expected a numeric or pointer element")
                return ""
            }
            if ffi.pointer(inner.clone()) && ffi.pointer(ffi.element(inner.clone())) {
                self.fail(i, "raw pointers support at most two levels")
                return ""
            }
            if ast.slice(ref raw_name, 4, 7) == "mut" { return self.mark(i, "$ptrmut<{inner}>") }
            return self.mark(i, "$ptrconst<{inner}>")
        }
        if raw_name.len() >= 3 && (ast.slice(ref raw_name, 0, 3) == "fn(" || (raw_name.len() >= 6 && ast.slice(ref raw_name, 0, 6) == "fnmut(")) {
            var parts = List<string>.new()
            for j in 0..self.count(i) {
                const spec = self.child(i, j)
                if self.kind(spec) != "Type" { continue }
                const inner = self.annotation(spec)
                if self.modes.get(spec) != "" { self.fail(spec, "callable types must be owned") }
                if inner == "void" && spec != self.last(i) { self.fail(spec, "void parameter") }
                parts.push(inner)
            }
            var family = "fn"
            if raw_name.get(2) != 40 { family = "fnmut" }
            return self.mark(i, container.apply(family, ref parts))
        }
        var base = self.text(self.child(i, 0))
        for idx in 0..self.count(i) {
            const part = self.nodes.borrow(self.child(i, idx))
            if part.kind == "Id" && part.mode == "" { base = part.text.clone(); break }
        }
        if base == "Option" || base == "Result" || base == "List" || base == "Box" {
            var arity = 2
            if base == "Result" { arity = 3 }
            var arguments = List<int>.new()
            for j in 0..self.count(i) {
                const arg = self.child(i, j)
                if self.kind(arg) == "Type" { arguments.push(arg) }
            }
            if arguments.len() + 1 != arity { self.fail(i, "invalid type arguments"); return "" }
            var key = "{base}<"
            for j in 1..arity {
                const inner = arguments.get(j - 1)
                const ty = self.annotation(inner)
                const arg = container.key(ty, self.modes.get(inner))
                if j > 1 { key = "{key}," }
                key = "{key}{arg}"
            }
            return self.shape(i, "{key}>")
        }
        const raw = bytes.from_utf8(ref name)
        if raw.len() > 0 && (raw.get(0) == 91 || raw.get(0) == 40) {
            for j in 0..self.count(i) {
                const inner = self.child(i, j)
                if self.kind(inner) == "Type" { self.annotation(inner) }
                if self.kind(inner) == "Number" { self.mark(inner, "int") }
            }
            return self.shape(i, name)
        }
        if name == "Self" && self.owner != "" {
            const concrete = self.owner.clone()
            return self.mark(i, concrete)
        }
        if numeric(ref name) || name == "string" || name == "boolean" || name == "char" || name == "void" {
            return self.mark(i, name)
        }
        const parameters = self.params(self.scope)
        if container.position(ref parameters, name.clone()) >= 0 { return self.mark(i, name) }
        const qualified = container.family(name.clone())
        if qualified != "" && self.global(qualified.clone()) >= 0 { base = qualified }
        const generic = self.global(base.clone())
        if self.kind(generic) == "RecordDecl" || self.kind(generic) == "Enum" {
            const formal = self.params(generic)
            var args = List<string>.new()
            for j in 1..self.count(i) {
                const arg = self.child(i, j)
                if self.kind(arg) == "Type" {
                    const ty = self.annotation(arg)
                    args.push(ty)
                }
            }
            if args.len() != formal.len() { self.fail(i, "wrong record type argument count"); return "" }
            if self.arity(self.scope) == 0 { self.bounds(generic, ref args, i) }
            self.targets.set(i, generic)
            return self.mark(i, container.apply(base, ref args))
        }
        const target = self.global(name.clone())
        if self.kind(target) != "RecordDecl" && self.kind(target) != "Enum" {
            self.fail(i, "unknown type '{name}'")
            return ""
        }
        self.targets.set(i, target)
        return self.mark(i, name)
    }
    declare signature(ref mut self, i:int) {
        self.scope = i
        var ty = "void"
        for j in 1..self.count(i) {
            const arg = self.child(i, j)
            const k = self.kind(arg)
            if k == "Parameter" {
                if self.text(arg) == "self" && (self.kind(i) != "Method" || j != 1) { self.fail(arg, "unexpected receiver"); return }
                if self.count(arg) == 1 {
                    const param = self.nodes.borrow(arg)
                    self.modes.set(arg, param.mode.clone())
                    if self.owner == "" || j != 1 { self.fail(arg, "invalid receiver"); return }
                    const owner = self.owner.clone()
                    self.mark(arg, owner)
                } else {
                    const spec = self.child(arg, 1)
                    const value = self.annotation(spec)
                    if self.text(arg) == "self" && value != self.owner { self.fail(arg, "receiver must have type Self"); return }
                    if value == "void" { self.fail(spec, "void parameter") }
                    self.mark(arg, value)
                    const saved_modes = self.modes.get(spec)
                    self.modes.set(arg, saved_modes)
                }
                continue
            }
            if k == "Type" {
                if j + 2 != self.count(i) && j + 1 != self.count(i) { self.fail(arg, "unexpected signature type"); return }
                ty = self.annotation(arg)
                const saved_modes = self.modes.get(arg)
                self.modes.set(i, saved_modes)
            }
        }
        self.mark(i, ty)
        const id = self.child(i, 0)
        self.link(id, i)
    }
    -- Register names before resolving signatures. No body is visited until
    -- all parameter types, members and return types have been collected.
    declare declarations(ref mut self, root:int) {
        self.register(root)
        for id in 0..root {
            if self.kind(id) != "TypeParam" { continue }
            const name = self.text(id)
            const kind = self.kind(self.global(name.clone()))
            if numeric(ref name) || name == "void" || name == "never" || name == "string" || name == "char" || name == "boolean" || kind == "Trait" || kind == "RecordDecl" || kind == "Enum" {
                self.fail(id, "duplicate or reserved type parameter")
                return
            }
        }
        for j in 0..self.count(root) {
            if self.problem >= 0 { return }
            const i = self.child(root, j)
            const k = self.kind(i)
            if k == "Foreign" {
                if self.arity(i) != 0 { self.fail(i, "foreign declarations cannot be generic"); return }
                for n in 1..self.count(i) {
                    const item = self.nodes.borrow(self.child(i, n))
                    if item.mode == "lifetime" { self.fail(i, "foreign declarations cannot have lifetimes"); return }
                }
                self.signature(i)
                continue
            }
            if k == "Function" {
                if self.text(i) == "main" && self.count(i) != 2 {
                    self.fail(i, "expected declare main()")
                    return
                }
                self.signature(i)
                continue
            }
            if k != "Impl" && k != "RecordDecl" && k != "Enum" && k != "Trait" { continue }
            const owner = self.text(i)
            if self.kind(self.global(owner.clone())) != "RecordDecl" && k != "Enum" && k != "Trait" {
                self.fail(i, "unknown implementation target '{owner}'")
                return
            }
            self.owner = owner.clone()
            self.mark(i, owner.clone())
            const id = self.child(i, 0)
            const target = self.global(owner.clone())
            if k == "Impl" {
                const formal = self.params(target)
                const given = self.params(i)
                if given.len() != formal.len() { self.fail(i, "impl must repeat record parameters"); return }
                var count = 0
                for idx in 0..self.count(i) {
                    const part = self.child(i, idx)
                    if self.kind(part) == "TraitBound" { self.fail(part, "impl cannot add trait bounds"); return }
                    if self.kind(part) == "Type" {
                        if count >= formal.len() || self.text(part) != formal.get(count) || given.get(count) != formal.get(count) { self.fail(part, "impl must repeat record parameters"); return }
                        count += 1
                    }
                }
                if count != formal.len() { self.fail(i, "impl must repeat record parameters"); return }
            } else { self.link(id, target) }
            for n in 1..self.count(i) {
                const member = self.child(i, n)
                const name = self.text(member)
                const tag = self.kind(member)
                if tag == "Id" { continue }
                if tag == "TypeParam" || tag == "TraitBound" || tag == "Type" { continue }
                if tag == "Method" || tag == "Variant" || tag == "Member" { self.parents.set(member, target) }
                if tag == "Method" && self.kind(self.global("{owner}.{name}")) == "Member" {
                    self.define("$method.{owner}.{name}", member)
                } else { self.define("{owner}.{name}", member) }
                if tag == "Method" {
                    self.signature(member)
                    if name == "drop" {
                        const recv = self.child(member, 1)
                        const decl = self.nodes.borrow(target)
                        const method = self.nodes.borrow(member)
                        if decl.mode != "class" || method.mode == "pub" || self.count(member) != 3 || self.kind(recv) != "Parameter" || self.text(recv) != "self" || self.modes.get(recv) != "mut" {
                            self.fail(member, "expected declare drop(ref mut self)")
                            return
                        }
                    }
                    if k == "Trait" {
                        const recv = self.child(member, 1)
                        if self.kind(recv) != "Parameter" || self.text(recv) != "self" || self.types.get(recv) != owner { self.fail(member, "trait method requires a Self receiver") }
                    }
                    continue
                }
                if tag == "Variant" {
                    self.signature(member)
                    self.mark(member, owner.clone())
                    continue
                }
                self.scope = i
                const spec = self.child(member, 1)
                const value = self.annotation(spec)
                self.mark(member, value)
                const saved_modes = self.modes.get(spec)
                self.modes.set(member, saved_modes)
                const field = self.child(member, 0)
                self.link(field, member)
            }
            self.owner = ""
        }
    }

    -- A shape points to an annotation or literal whose children give the
    -- element types. Intern it once so projections also work through locals.
    declare shape(ref mut self, i:int, ty:string):string {
        const key = "#{ty}"
        if self.global(key.clone()) < 0 {
            self.symbols.push(Symbol { name:key; node:i })
        }
        return self.mark(i, ty)
    }
    declare payload_value(ref mut self, arg:int, ty:string, pos:int) {
        const slot = container.slot(ty, pos)
        self.expect(arg, slot.0)
        if self.modes.get(arg) != slot.1 { self.fail(arg, "container payload reference mode mismatch") }
        if slot.1 == "mut" && self.kind(arg) == "Id" { self.fail(arg, "use ref mut to reborrow an exclusive payload") }
    }
    declare heap_call(ref mut self, i:int, base:int, ty:string, method:string):string {
        const list = container.family(ty.clone()) == "List"
        const element = container.slot(ty.clone(), 1)
        const write = method == "set" || method == "borrow_mut" || (list && (method == "push" || method == "clear" || method == "pop"))
        if write && !self.writable(base) { self.fail(base, "mutable container required"); return "" }
        var pos = 1
        if list && (method == "get" || method == "borrow" || method == "borrow_mut" || method == "set") {
            const index = self.child(i, pos)
            if index < 0 { self.fail(i, "missing list index"); return "" }
            self.expect(index, "int")
            pos += 1
        }
        if method == "set" || (list && method == "push") {
            const value = self.child(i, pos)
            if value < 0 { self.fail(i, "missing element"); return "" }
            self.payload_value(value, ty.clone(), 1)
            pos += 1
        }
        if self.count(i) != pos { self.fail(i, "wrong container argument count"); return "" }
        if method == "borrow" || method == "borrow_mut" {
            if method == "borrow_mut" && element.1 == "ref" { self.fail(i, "cannot upgrade shared element"); return "" }
            var mode = "ref"
            if method == "borrow_mut" { mode = "mut" }
            self.modes.set(i, mode)
            return element.0
        }
        if method == "get" && element.1 == "mut" { self.fail(i, "cannot copy exclusive element"); return "" }
        if method == "get" || (!list && method == "into_inner") {
            self.modes.set(i, element.1)
            return element.0
        }
        if list && method == "len" { return "int" }
        if list && method == "is_empty" { return "boolean" }
        if list && method == "pop" {
            const inner = container.key(element.0, element.1)
            return "Option<{inner}>"
        }
        if write { return "void" }
        self.fail(i, "unknown container method")
        return ""
    }
    declare constructor(ref mut self, i:int, name:string, hint:string):string {
        const family = container.family(hint.clone())
        if (name == "Some" && family != "Option") || (name != "Some" && family != "Result") {
            self.fail(i, "expected matching Option or Result type")
            return ""
        }
        if self.count(i) != 2 { self.fail(i, "constructor requires one argument"); return "" }
        var slot = 1
        if name == "Err" { slot = 2 }
        const arg = self.child(i, 1)
        self.payload_value(arg, hint.clone(), slot)
        return hint
    }
    declare propagate(ref mut self, i:int):string {
        const arg = self.child(i, 0)
        const ty = self.expr(arg, "")
        const family = container.family(ty.clone())
        if (family != "Option" && family != "Result") || container.family(self.returns.clone()) != family {
            self.fail(i, "incompatible propagation target")
            return ""
        }
        if family == "Result" {
            const source = container.slot(ty.clone(), 2)
            const dest = container.slot(self.returns.clone(), 2)
            if source.0 != dest.0 || source.1 != dest.1 { self.fail(i, "incompatible error types") }
        }
        const inner = container.slot(ty, 1)
        self.modes.set(i, inner.1)
        return inner.0
    }
    declare aggregate(ref mut self, i:int, array:boolean, hint:string):string {
        const count = self.count(i)
        if array && container.family(hint.clone()) == "List" {
            for j in 0..count {
                const arg = self.child(i, j)
                self.payload_value(arg, hint.clone(), 1)
            }
            return hint
        }
        if count == 0 { self.fail(i, "empty aggregate"); return "" }
        const expected = self.global("#{hint}")
        var tuple = "("
        var element = ""
        for j in 0..count {
            const item = self.child(i, j)
            var context = element.clone()
            if expected >= 0 {
                var index = j
                if array { index = 0 }
                const slot = self.child(expected, index)
                if slot >= 0 { context = self.types.get(slot) }
            }
            const ty = self.expect(item, context)
            if array { element = ty; continue }
            if j > 0 { tuple = "{tuple}," }
            tuple = "{tuple}{ty}"
        }
        if array { return self.shape(i, "[{element};{count}]") }
        if count == 1 { tuple = "{tuple}," }
        return self.shape(i, "{tuple})")
    }
    declare project(ref mut self, i:int, array:boolean):string {
        const base = self.child(i, 0)
        const index = self.child(i, 1)
        const ty = self.expr(base, "")
        if array && container.family(ty.clone()) == "List" {
            self.expect(index, "int")
            const element = container.slot(ty, 1)
            self.modes.set(i, element.1)
            return element.0
        }
        const shape = self.global("#{ty}")
        const raw = bytes.from_utf8(ref ty)
        if shape < 0 || (array && raw.get(0) != 91) || (!array && raw.get(0) != 40) {
            self.fail(i, "invalid projection on {ty}")
            return ""
        }
        if array {
            self.expect(index, "int")
            return self.types.get(self.child(shape, 0))
        }
        const number = self.text(index)
        self.mark(index, "int")
        for n in 0..self.count(shape) {
            if number == "{n}" { return self.types.get(self.child(shape, n)) }
        }
        self.fail(index, "tuple field out of range")
        return ""
    }
    declare variant(ref self, name:string):int {
        var found = -1
        for i in 0..self.symbols.len() {
            const entry = self.symbols.borrow(i)
            if self.kind(entry.node) == "Variant" && self.text(entry.node) == name {
                if found >= 0 { return -1 }
                found = entry.node
            }
        }
        return found
    }
    declare matching(ref mut self, i:int):boolean {
        const subject = self.child(i, 0)
        const ty = self.expr(subject, "")
        const family = container.family(ty.clone())
        var base = ty.clone()
        if family != "" { base = family.clone() }
        const decl = self.global(base.clone())
        const formal = self.params(decl)
        const args = container.arguments(ty.clone(), formal.len())
        const builtin = family == "Option" || family == "Result"
        if !builtin && self.kind(decl) != "Enum" { self.fail(subject, "expected enum"); return false }
        var variants = 0
        for j in 1..self.count(decl) { if self.kind(self.child(decl, j)) == "Variant" { variants += 1 } }
        if builtin { variants = 2 }
        const saved = self.locals.len()
        const fields_before = self.initialized_fields.clone()
        const before = self.ready.clone()
        var seen = List<int>.new()
        var wildcard = false
        var exits = true
        var merged_fields = List<string>.new()
        var merged = self.ready.clone()
        var first = true
        for n in 1..self.count(i) {
            const arm = self.child(i, n)
            var offset = 0
            if self.text(self.child(arm, 0)) == base && self.count(arm) > 2 { offset = 1 }
            const label = self.child(arm, offset)
            const name = self.text(label)
            if wildcard { self.fail(label, "unreachable case"); return false }
            if name == "_" {
                wildcard = true
                if self.count(arm) != 2 { self.fail(arm, "wildcard takes no bindings"); return false }
            } else {
                var target = self.global("{base}.{name}")
                if builtin {
                    if (family == "Option" && name == "Some") || (family == "Result" && name == "Ok") { target = 1 }
                    if (family == "Option" && name == "None") || (family == "Result" && name == "Err") { target = 2 }
                }
                if target < 0 || (!builtin && self.kind(target) != "Variant") { self.fail(label, "unknown variant '{name}'"); return false }
                for j in 0..seen.len() {
                    if seen.get(j) == target { self.fail(label, "duplicate case"); return false }
                }
                seen.push(target)
                var fields = 0
                if builtin {
                    if name != "None" { fields = 1 }
                } else {
                    const layout = self.specialize(decl, ref args, i)
                    self.link(label, target + layout - decl)
                    fields = self.count(target) - 1
                }
                if self.count(arm) != fields + 2 + offset { self.fail(arm, "variant arity mismatch"); return false }
                for j in 1..fields + 1 {
                    const id = self.child(arm, j + offset)
                    const key = self.text(id)
                    var value = ""
                    var mode = ""
                    if builtin {
                        const inner = container.slot(ty.clone(), target)
                        value = inner.0
                        mode = inner.1
                    } else {
                        value = container.substitute(self.types.get(self.child(target, j)), ref formal, ref args)
                    }
                    if self.modes.get(subject) != "" { mode = self.modes.get(subject) }
                    if key != "_" { self.bind(key, id, value, mode, true) }
                }
            }
            const body = self.last(arm)
            if !self.block(body) {
                exits = false
                for j in 0..saved {
                    const symbol = self.locals.borrow(j)
                    const ready = self.ready.get(symbol.node) && (first || merged.get(symbol.node))
                    merged.set(symbol.node, ready)
                }
                if first { merged_fields = self.initialized_fields.clone() }
                else { merged_fields = common_fields(ref merged_fields, ref self.initialized_fields) }
                first = false
            }
            self.leave(saved)
            self.initialized_fields = fields_before.clone()
            self.ready = before.clone()
        }
        if !wildcard && seen.len() != variants { self.fail(i, "non-exhaustive match") }
        self.initialized_fields = merged_fields
        self.ready = merged
        return exits
    }
    declare expect(ref mut self, i:int, expected:string):string {
        const actual = self.expr(i, expected.clone())
        if expected != "" && actual != expected && actual != "never" {
            const want = ffi.display(expected)
            const got = ffi.display(actual.clone())
            self.fail(i, "expected {want}, found {got}")
        }
        return actual
    }
    declare writable(ref self, i:int):boolean {
        if self.kind(i) == "Field" || self.kind(i) == "Index" {
            if self.modes.get(i) == "ref" { return false }
            return self.writable(self.child(i, 0))
        }
        if self.kind(i) != "Id" { return false }
        const decl = self.targets.get(i)
        if decl < 0 { return false }
        return self.mutable_binding(decl)
    }
    declare resolve(ref mut self, i:int, read:boolean):string {
        const name = self.text(i)
        var decl = self.local(name.clone())
        if decl < 0 { self.fail(i, "unknown binding '{name}'"); return "" }
        if self.frames.len() > 0 { decl = self.capture(i, decl) }
        if read && self.kind(decl) != "Capture" && !self.ready.get(decl) { self.fail(i, "uninitialized binding '{name}'") }
        self.link(i, decl)
        return self.types.get(decl)
    }
    declare private_member(ref self, site:int, target:int):boolean {
        const member = self.nodes.borrow(target)
        const caller = self.nodes.borrow(site)
        return member.mode != "pub" && member.file != caller.file
    }
    declare receiver_name(ref self, i:int):string {
        const name = self.text(i)
        if name == "Self" && self.owner != "" {
            const family = container.family(self.owner.clone())
            if family != "" { return family }
            return self.owner.clone()
        }
        if self.kind(i) == "Id" && self.local(name.clone()) < 0 {
            const node = self.nodes.borrow(i)
            if node.global_name != "" && node.global_name != "@" { return node.global_name.clone() }
        }
        return name
    }
    declare field_base(ref self, site:int):int {
        var at = site
        while self.kind(at) == "Field" {
            if self.kind(self.child(at, 1)) != "Id" { return -1 }
            at = self.child(at, 0)
        }
        if self.kind(at) != "Id" { return -1 }
        return at
    }
    declare field_key(ref self, root:int, site:int):string {
        var at = site
        var suffix = ""
        while self.kind(at) == "Field" {
            const name = self.text(self.child(at, 1))
            suffix = ".{name}{suffix}"
            at = self.child(at, 0)
        }
        return "{root}{suffix}"
    }
    declare field_ready(ref self, key:string):boolean {
        for j in 0..self.initialized_fields.len() {
            if covers_field(key.clone(), self.initialized_fields.get(j)) { return true }
        }
        return false
    }
    -- Promote only complete subtrees. A sibling may still be empty.
    declare initialize_field(ref mut self, root:int, site:int) {
        var at = site
        loop {
            const key = self.field_key(root, at)
            if !self.field_ready(key.clone()) { self.initialized_fields.push(key) }
            if self.kind(at) == "Id" { self.ready.set(root, true); return }
            const parent = self.parents.get(self.targets.get(at))
            if parent < 0 { return }
            at = self.child(at, 0)
            const base = self.field_key(root, at)
            for j in 1..self.count(parent) {
                const part = self.child(parent, j)
                if self.kind(part) != "Member" { continue }
                const name = self.text(part)
                if !self.field_ready("{base}.{name}") { return }
            }
        }
    }
    declare member(ref mut self, i:int, writing:boolean):int {
        const base = self.child(i, 0)
        const field = self.child(i, 1)
        const name = self.text(field)
        const prefix = self.receiver_name(base)
        const item = self.global(prefix.clone())
        if self.kind(item) == "Enum" && self.local(prefix.clone()) < 0 {
            const target = self.global("{prefix}.{name}")
            if self.kind(target) != "Variant" || self.count(target) != 1 {
                self.fail(field, "expected unit variant")
                return -1
            }
            self.link(base, item)
            self.link(field, target)
            self.link(i, target)
            return target
        }
        var full = ""
        const origin = self.field_base(i)
        if origin >= 0 && self.local(self.text(origin)) >= 0 {
            if base == origin { full = self.resolve(base, false) }
            else {
                if self.member(base, true) < 0 { return -1 }
                full = self.types.get(base)
            }
            const root = self.targets.get(origin)
            if root < 0 { return -1 }
            if !self.ready.get(root) {
                const label = self.text(origin)
                if writing && self.global("{full}.drop") >= 0 && !self.field_ready(self.field_key(root, base)) {
                    self.fail(i, "initialize class with destructor as a whole")
                    return -1
                }
                if !writing && !self.field_ready(self.field_key(root, i)) { self.fail(origin, "uninitialized binding '{label}'"); return -1 }
            }
        } else { full = self.expr(base, "") }
        var owner = container.family(full.clone())
        if owner == "" { owner = full.clone() }
        const decl = self.global("{owner}.{name}")
        if self.kind(decl) != "Member" { self.fail(field, "unknown member '{owner}.{name}'"); return -1 }
        if self.private_member(field, decl) { self.fail(field, "private field"); return -1 }
        self.link(field, decl)
        self.link(i, decl)
        const parent = self.global(owner)
        const formal = self.params(parent)
        const args = container.arguments(full, formal.len())
        const layout = self.specialize(parent, ref args, i)
        const member = decl + layout - parent
        self.link(field, member)
        self.link(i, member)
        return member
    }
    declare record(ref mut self, i:int, hint:string):string {
        const id = self.child(i, 0)
        var name = self.text(id)
        if self.kind(id) == "Apply" { name = self.text(self.child(id, 0)) }
        var context = hint
        if name == "Self" {
            context = self.owner.clone()
            name = container.family(context.clone())
            if name == "" { name = context.clone() }
        }
        const decl = self.global(name.clone())
        if self.kind(decl) != "RecordDecl" { self.fail(id, "unknown record '{name}'"); return "" }
        self.link(id, decl)
        self.link(i, decl)
        const formal = self.params(decl)
        var args = container.arguments(context, formal.len())
        if self.kind(id) == "Apply" {
            args = self.explicit_args(id, formal.len())
            if self.problem >= 0 { return "" }
        }
        var seen = List<int>.new()
        var j = 1
        while j < self.count(i) {
            const field = self.child(i, j)
            const value = self.child(i, j + 1)
            const key = self.text(field)
            const target = self.global("{name}.{key}")
            if self.kind(target) != "Member" { self.fail(field, "unknown field '{key}'"); return "" }
            if self.private_member(field, target) { self.fail(field, "private field"); return "" }
            for n in 0..seen.len() {
                if seen.get(n) == target { self.fail(field, "duplicate field '{key}'"); return "" }
            }
            seen.push(target)
            self.link(field, target)
            const ty = self.types.get(target)
            self.infer_arg(value, ty, ref formal, ref mut args)
            if self.modes.get(target) != "" && self.modes.get(target) != self.modes.get(value) { self.fail(value, "reference field mode mismatch") }
            j += 2
        }
        for n in 1..self.count(decl) {
            const field = self.child(decl, n)
            if self.kind(field) != "Member" || self.count(field) > 2 { continue }
            var found = false
            for m in 0..seen.len() { if seen.get(m) == field { found = true } }
            if !found {
                const key = self.text(field)
                self.fail(i, "missing field '{key}'")
            }
        }
        for k in 0..args.len() { if args.get(k) == "" { self.fail(i, "cannot infer record type argument"); return "" } }
        const layout = self.specialize(decl, ref args, i)
        self.link(id, layout)
        self.link(i, layout)
        for field in 0..seen.len() {
            const site = self.child(i, 1 + field * 2)
            const concrete = seen.get(field) + layout - decl
            self.link(site, concrete)
        }
        return container.apply(name, ref args)
    }
    declare infer_arg(ref mut self, arg:int, pattern:string, formal:ref List<string>, args:ref mut List<string>) {
        const expected = container.substitute(pattern.clone(), ref formal, ref args)
        var missing = false
        for j in 0..args.len() { if args.get(j) == "" { missing = true } }
        if !missing { self.expect(arg, expected); return }
        var context = ""
        if expected == pattern && container.family(pattern.clone()) == "" { context = expected }
        const actual = self.expr(arg, context)
        if !container.unify(pattern, actual, ref formal, ref mut args) { self.fail(arg, "conflicting types in generic argument") }
    }
    declare unit(ref mut self, i:int, variant:int, apply:int, hint:string):string {
        const name = self.types.get(variant)
        const size = self.arity(variant)
        var args = container.arguments(hint, size)
        if apply >= 0 { args = self.explicit_args(apply, size) }
        for j in 0..args.len() { if args.get(j) == "" { self.fail(i, "cannot infer enum type argument"); return "" } }
        const parent = self.parents.get(variant)
        const layout = self.specialize(parent, ref args, i)
        self.link(i, variant + layout - parent)
        return container.apply(name, ref args)
    }
    declare builtin(ref mut self, i:int, name:string):string {
        const argc = self.count(i) - 1
        if name == "$prevent" {
            if argc != 0 { self.fail(i, "expected no arguments") }
            return "never"
        }
        const arg = self.child(i, 1)
        if name == "assert_eq" || name == "assert_ne" {
            if argc != 2 { self.fail(i, "expected two arguments"); return "" }
            const left = self.expr(arg, "")
            const right = self.child(i, 2)
            self.expect(right, left)
            return "void"
        }
        if argc != 1 { self.fail(i, "expected one argument"); return "" }
        if name == "assert" { self.expect(arg, "boolean"); return "void" }
        if name == "panic" { self.expect(arg, "string"); return "never" }
        if name == "string.new" { self.expect(arg, "string"); return "string" }
        const ty = self.expr(arg, "")
        if ffi.pointer(ty.clone()) { self.fail(arg, "cannot print a raw C pointer") }
        if ty == "void" { self.fail(arg, "cannot print void") }
        return "void"
    }
    declare call(ref mut self, i:int, hint:string):string {
        var callee = self.child(i, 0)
        var apply = -1
        var concrete = ""
        if self.kind(callee) == "Apply" {
            apply = callee
            callee = self.child(callee, 0)
        }
        var name = self.text(callee)
        var receiver = -1
        if self.kind(callee) == "Id" && self.local(name.clone()) >= 0 {
            if apply >= 0 { self.fail(apply, "callable does not take type arguments"); return "" }
            return self.indirect_call(i, callee)
        }
        if self.kind(callee) == "Field" {
            const base = self.child(callee, 0)
            const field = self.child(callee, 1)
            const method = self.text(field)
            var prefix = self.receiver_name(base)
            if self.kind(base) == "Apply" {
                apply = base
                prefix = self.text(self.child(base, 0))
            }
            const item = self.global(prefix.clone())
            if method == "new" && self.kind(base) == "Apply" {
                const family = self.text(self.child(base, 0))
                if family == "List" || family == "Box" {
                    const spec = self.child(base, 1)
                    if self.count(base) != 2 { self.fail(i, "expected one element type"); return "" }
                    const inner = self.annotation(spec)
                    const key = container.key(inner, self.modes.get(spec))
                    const ty = "{family}<{key}>"
                    if family == "Box" && self.count(i) == 2 {
                        const arg = self.child(i, 1)
                        self.payload_value(arg, ty.clone(), 1)
                    } else { if family != "List" || self.count(i) != 1 { self.fail(i, "wrong constructor argument count") } }
                    return ty
                }
            }
            if prefix == "Box" && method == "new" && self.local(prefix.clone()) < 0 {
                if self.count(i) != 2 { self.fail(i, "Box.new requires one argument"); return "" }
                const arg = self.child(i, 1)
                const inner = self.expr(arg, "")
                if self.modes.get(arg) == "mut" && self.kind(arg) == "Id" { self.fail(arg, "use ref mut to reborrow an exclusive payload") }
                const key = container.key(inner, self.modes.get(arg))
                return "Box<{key}>"
            }
            if self.kind(base) == "Str" && method == "new" { return self.builtin(i, "string.new") }
            if (self.kind(base) == "Id" || self.kind(base) == "Apply") && self.local(prefix) < 0 && item >= 0 {
                self.link(base, item)
                const owner = self.types.get(item)
                if owner == "std.io" && method == "println" { return self.builtin(i, "println") }
                name = "{owner}.{method}"
            } else {
                receiver = base
                const ty = self.expr(base, "")
                if method == "clone" && self.count(i) == 1 {
                    if container.exclusive(ty.clone()) { self.fail(i, "cannot clone exclusive payload") }
                    return ty
                }
                if container.heap(ty.clone()) { return self.heap_call(i, base, ty, method) }
                const family = container.family(ty.clone())
                name = "{ty}.{method}"
                if family != "" { concrete = ty; name = "{family}.{method}" }
            }
        }
        if name == "$format" || name == "$to_string" {
            const first = self.child(i, 1)
            if first < 0 { self.fail(i, "expected format argument"); return "" }
            var literal = self.nodes.get(first)
            if name == "$format" {
                if literal.kind != "Text" { self.fail(i, "expected format literal"); return "" }
                var pos = 2
                for j in 0..literal.children.len() {
                    const id = literal.children.get(j)
                    var part = self.nodes.get(id)
                    if part.children.len() == 0 {
                        const value = self.child(i, pos)
                        if value < 0 { self.fail(id, "missing format argument"); return "" }
                        part.children.push(value)
                        self.nodes.set(id, part)
                        pos += 1
                    }
                }
                if pos != self.count(i) { self.fail(i, "unused format argument"); return "" }
                var old = self.nodes.get(first)
                old.kind = "TemplateText"
                self.nodes.set(first, old)
            } else {
                if self.count(i) != 2 { self.fail(i, "expected one value"); return "" }
                const field = self.generated(i, "Interpolation", "", [first])
                literal = self.nodes.get(i)
                literal.kind = "Text"
                literal.text = "\"{{}}\""
                literal.end = literal.start + 4
                var part = self.nodes.get(field)
                part.start = literal.start + 1
                part.end = literal.start + 3
                self.nodes.set(field, part)
                literal.children = [field]
            }
            self.nodes.set(i, literal)
            return self.infer(i, hint)
        }
        if name == "$array_len" {
            const arg = self.child(i, 1)
            if self.count(i) != 2 { self.fail(i, "expected one array"); return "" }
            const array = self.expr(arg, "")
            if container.family(array.clone()) != "[" { self.fail(arg, "expected fixed array"); return "" }
            const length = container.slot(array, 2)
            var literal = self.nodes.get(i)
            literal.kind = "Number"
            literal.text = length.0
            literal.children = List<int>.new()
            self.nodes.set(i, literal)
            return "int"
        }
        if name == "$key_hash" {
            const arg = self.child(i, 1)
            if self.count(i) != 2 || self.kind(arg) != "Unary.Ref" { self.fail(i, "expected shared scalar key"); return "" }
            const key = self.expr(arg, "")
            if !numeric(ref key) && key != "string" && key != "boolean" && key != "char" { self.fail(i, "expected scalar key") }
            return "int"
        }
        if name == "$byte_count" || name == "$join_strings" || name == "$string_data" || name == "$take_utf8" {
            var size = 2
            if name == "$join_strings" { size = 3 }
            if self.count(i) != size { self.fail(i, "invalid string intrinsic arity"); return "" }
            for j in 1..size {
                const arg = self.child(i, j)
                if name == "$take_utf8" {
                    self.expect(arg, "$ptrmut<u8>")
                    if self.kind(arg) == "Unary.Ref" || self.kind(arg) == "Unary.Mut" { self.fail(arg, "expected owned pointer") }
                } else {
                    self.expect(arg, "string")
                    if self.kind(arg) != "Unary.Ref" { self.fail(arg, "expected ref string") }
                }
            }
            if name == "$byte_count" { return "int" }
            if name == "$string_data" { return "$ptrconst<u8>" }
            return "string"
        }
        if name == "c_callback" { return self.callback(i) }
        if name == "ptr_offset" {
            if self.count(i) != 3 { self.fail(i, "ptr_offset expects a pointer and a usize"); return "" }
            const address = self.child(i, 1)
            const index = self.child(i, 2)
            const ty = self.raw_address(i, address)
            self.expect(index, "usize")
            if self.kind(index) == "Unary.Ref" || self.kind(index) == "Unary.Mut" { self.fail(index, "expected owned offset") }
            return ty
        }
        var target = self.global(name.clone())
        if self.kind(target) == "Function" && self.count(i) > 1 {
            const function = self.nodes.borrow(target)
            const alternative = function.global_name.clone()
            if alternative != "" {
                const arg = self.child(i, 1)
                const array = self.expr(arg, "")
                if container.family(array.clone()) == "[" {
                    const element = container.slot(array.clone(), 1)
                    target = self.global(alternative)
                    concrete = "Array<{array},{element.0}>"
                }
            }
        }
        if self.kind(target) == "Member" { target = self.global("$method.{name}") }
        if target < 0 { target = self.variant(name.clone()) }
        if name == "$println" || name == "$prevent" { return self.builtin(i, name) }
        if target < 0 && (name == "panic" || name == "assert" || name == "assert_eq" || name == "assert_ne") {
            return self.builtin(i, name)
        }
        if self.kind(target) == "Foreign" && !self.unsafe_block { self.fail(callee, "foreign call requires an unsafe block"); return "" }
        if self.kind(target) != "Foreign" && self.kind(target) != "Function" && self.kind(target) != "Method" && self.kind(target) != "Variant" {
            self.fail(callee, "unknown function '{name}'")
            return ""
        }
        if self.kind(target) == "Method" && self.text(target) == "drop" { self.fail(callee, "cannot call destructor explicitly"); return "" }
        if self.kind(target) == "Method" && self.private_member(callee, target) { self.fail(callee, "private method"); return "" }
        self.link(callee, target)
        if self.kind(callee) == "Field" {
            const field = self.child(callee, 1)
            self.link(field, target)
        }
        const formal = self.params(target)
        var args = container.arguments(concrete, formal.len())
        const parent = self.parents.get(target)
        const variant = self.kind(target) == "Variant"
        if apply >= 0 {
            args = self.explicit_args(apply, formal.len())
            if self.problem >= 0 { return "" }
        }
        if hint != "" && formal.len() > 0 {
            var pattern = self.types.get(target)
            if parent >= 0 && pattern == self.text(parent) { pattern = container.apply(pattern.clone(), ref formal) }
            if !container.unify(pattern, hint.clone(), ref formal, ref mut args) { self.fail(i, "generic result type mismatch"); return "" }
        }
        var pos = 1
        for n in 1..self.count(target) {
            const param = self.child(target, n)
            if self.kind(param) != "Parameter" { continue }
            const expected = self.types.get(param)
            const mode = self.modes.get(param)
            if self.text(param) == "self" && self.kind(target) == "Method" {
                if receiver < 0 { self.fail(i, "missing receiver"); return "" }
                if mode == "mut" && !self.writable(receiver) { self.fail(receiver, "mutable receiver required") }
                receiver = -1
                continue
            }
            const arg = self.child(i, pos)
            if arg < 0 { self.fail(i, "too few arguments to '{name}'"); return "" }
            self.infer_arg(arg, expected, ref formal, ref mut args)
            const passed = self.kind(arg)
            if mode == "mut" && passed != "Unary.Mut" { self.fail(arg, "expected ref mut argument") }
            if mode == "ref" && passed != "Unary.Ref" { self.fail(arg, "expected ref argument") }
            if mode == "" && (passed == "Unary.Ref" || passed == "Unary.Mut") { self.fail(arg, "expected owned argument") }
            pos += 1
        }
        if receiver >= 0 { self.fail(i, "unexpected receiver") }
        if pos != self.count(i) { self.fail(i, "too many arguments to '{name}'") }
        for j in 0..args.len() { if args.get(j) == "" { self.fail(i, "cannot infer type argument"); return "" } }
        if variant {
            const layout = self.specialize(parent, ref args, i)
            const concrete_variant = target + layout - parent
            self.link(callee, concrete_variant)
            self.link(i, concrete_variant)
            if self.kind(callee) == "Field" {
                const field = self.child(callee, 1)
                self.link(field, concrete_variant)
            }
            return container.apply(self.types.get(target), ref args)
        }
        const instance = self.specialize(target, ref args, i)
        self.link(i, instance)
        self.link(callee, instance)
        if self.kind(callee) == "Field" {
            const field = self.child(callee, 1)
            self.link(field, instance)
        }
        if apply >= 0 && apply != self.child(callee, 0) { self.link(apply, instance) }
        return self.types.get(instance)
    }
    declare binary(ref mut self, i:int, op:string, hint:string):string {
        const a = self.child(i, 0)
        const b = self.child(i, 1)
        if op == "Binary.As" {
            const from = self.expr(a, "")
            const to = self.annotation(b)
            if ffi.pointer(from.clone()) || ffi.pointer(to.clone()) {
                if !self.unsafe_block { self.fail(i, "raw pointer cast requires an unsafe block") }
                if (!ffi.pointer(from.clone()) && from != "usize") || (!ffi.pointer(to.clone()) && to != "usize") || self.modes.get(b) != "" || self.kind(a) == "Unary.Ref" || self.kind(a) == "Unary.Mut" {
                    self.fail(i, "invalid pointer conversion")
                }
                return to
            }
            if (!numeric(ref from) && from != "char") || (!numeric(ref to) && to != "char") {
                self.fail(i, "invalid scalar cast")
            }
            return to
        }
        if op == "Binary.And" || op == "Binary.Or" {
            self.expect(a, "boolean")
            self.expect(b, "boolean")
            return "boolean"
        }
        const equal = op == "Binary.Equal" || op == "Binary.NotEqual"
        const order = op == "Binary.Less" || op == "Binary.Greater" || op == "Binary.Le" || op == "Binary.Ge"
        var context = hint
        if equal || order { context = "" }
        var left = ""
        if self.kind(a) == "Number" && self.kind(b) != "Number" {
            left = self.expr(b, context)
            self.expect(a, left.clone())
        } else {
            left = self.expr(a, context)
            self.expect(b, left.clone())
        }
        if equal && (ffi.pointer(left.clone()) || numeric(ref left) || left == "string" || left == "char" || left == "boolean") { return "boolean" }
        if order && (numeric(ref left) || left == "char") { return "boolean" }
        const arithmetic = op == "Binary.Plus" || op == "Binary.Minus" || op == "Binary.Star" || op == "Binary.Slash" || op == "Binary.Percent"
        if !integer(ref left) && !(arithmetic && numeric(ref left)) { self.fail(i, "invalid operands for {op}: {left}") }
        return left
    }
    declare expr(ref mut self, i:int, hint:string):string {
        if self.problem >= 0 { return "" }
        if self.depth >= 128 { self.fail(i, "expression nesting limit exceeded"); return "" }
        self.depth += 1
        const inferred = self.infer(i, hint.clone())
        const value = self.coerce(i, inferred, hint)
        self.depth -= 1
        return self.mark(i, value)
    }
    declare infer(ref mut self, i:int, hint:string):string {
        const k = self.kind(i)
        const a = self.child(i, 0)
        if k == "Number" {
            var ty = "int"
            if numeric(ref hint) { ty = hint }
            const digits = self.text(i)
            if !fits(ref digits, ref ty, false) { self.fail(i, "integer out of range for {ty}") }
            return ty
        }
        if k == "Decimal" {
            if hint == "f32" { return hint }
            return "number"
        }
        if k == "True" || k == "False" { return "boolean" }
        if k == "Char" { return "char" }
        if k == "CString" { return "$ptrconst<u8>" }
        if k == "Unary.Star" {
            const address = self.raw_address(i, a)
            return ffi.element(address)
        }
        if k == "Text" {
            for n in 0..self.count(i) {
                const field = self.child(i, n)
                const inner = self.child(field, 0)
                if inner < 0 { self.fail(field, "empty interpolation requires fmt.format"); return "" }
                const input = self.expr(inner, "")
                const spec = self.text(field)
                if !valid_format(ref spec, ref input) { self.fail(field, "unsupported format specifier or type"); return "" }
            }
            return "string"
        }
        if k == "ResultValue" {
            if !self.in_contract || self.returns == "void" { self.fail(i, "result requires a value contract") }
            return self.returns.clone()
        }
        if k == "Try" { return self.propagate(i) }
        if k == "Id" {
            const name = self.text(i)
            if (name == "none" || name == "None") && container.family(hint.clone()) == "Option" { return hint }
            if self.local(name.clone()) < 0 {
                var fn_id = self.global(name.clone())
                if fn_id < 0 {
                    const id = self.nodes.borrow(i)
                    if id.global_name != "" { fn_id = self.global(id.global_name.clone()) }
                }
                if self.kind(fn_id) == "Function" {
                    if self.arity(fn_id) != 0 { self.fail(i, "generic function requires specialization"); return "" }
                    self.targets.set(i, fn_id)
                    return self.callable(fn_id, false)
                }
                const variant = self.variant(name.clone())
                if variant >= 0 && self.count(variant) == 1 { return self.unit(i, variant, -1, hint) }
            }
            return self.resolve(i, true)
        }
        if k == "Call" {
            const name = self.text(a)
            if (name == "Some" || name == "Ok" || name == "Err") && self.global(name.clone()) < 0 && self.variant(name.clone()) < 0 {
                return self.constructor(i, name, hint)
            }
            return self.call(i, hint)
        }
        if k == "Record" { return self.record(i, hint) }
        if k == "Array" || k == "Tuple" { return self.aggregate(i, k == "Array", hint) }
        if k == "Index" { return self.project(i, true) }
        if k == "Field" {
            var prefix = self.receiver_name(a)
            var apply = -1
            if self.kind(a) == "Apply" { apply = a; prefix = self.text(self.child(a, 0)) }
            if self.kind(self.global(prefix.clone())) == "Enum" && self.local(prefix.clone()) < 0 {
                const label = self.text(self.child(i, 1))
                const variant = self.global("{prefix}.{label}")
                if self.kind(variant) != "Variant" || self.count(variant) != 1 { self.fail(i, "expected unit variant"); return "" }
                return self.unit(i, variant, apply, hint)
            }
            if self.kind(self.child(i, 1)) == "Number" { return self.project(i, false) }
            const decl = self.member(i, false)
            if decl < 0 { return "" }
            return self.types.get(i)
        }
        if k == "Unary.Ref" || k == "Unary.Mut" || k == "Unary.Move" {
            if self.kind(a) != "Id" && self.kind(a) != "Field" && self.kind(a) != "Index" {
                self.fail(a, "expected a binding or projection")
                return ""
            }
            const value = self.expr(a, hint)
            if k == "Unary.Mut" && !self.writable(a) { self.fail(a, "cannot borrow immutable binding as mutable") }
            if k == "Unary.Ref" { self.modes.set(i, "ref") }
            if k == "Unary.Mut" { self.modes.set(i, "mut") }
            return value
        }
        if k == "Unary.Bang" { return self.expect(a, "boolean") }
        if k == "Unary.Minus" && self.kind(a) == "Number" {
            var ty = "int"
            if numeric(ref hint) { ty = hint }
            const digits = self.text(a)
            if !fits(ref digits, ref ty, true) { self.fail(i, "integer out of range for {ty}") }
            return self.mark(a, ty)
        }
        if k == "Unary.Minus" || k == "Unary.Tilde" {
            const ty = self.expr(a, hint)
            if !numeric(ref ty) || (k == "Unary.Tilde" && !integer(ref ty)) { self.fail(i, "invalid operand for {k}") }
            return ty
        }
        if k == "Binary.As" || k == "Binary.And" || k == "Binary.Or" || k == "Binary.Equal" || k == "Binary.NotEqual" || k == "Binary.Less" || k == "Binary.Greater" || k == "Binary.Le" || k == "Binary.Ge" {
            return self.binary(i, k, hint)
        }
        if k == "Binary.Plus" || k == "Binary.Minus" || k == "Binary.Star" || k == "Binary.Slash" || k == "Binary.Percent" || k == "Binary.Pipe" || k == "Binary.Amp" || k == "Binary.Caret" || k == "Binary.Shl" || k == "Binary.Shr" {
            return self.binary(i, k, hint)
        }
        self.fail(i, "unsupported expression {k}")
        return ""
    }

    declare binding(ref mut self, i:int) {
        const name = self.text(i)
        var value = self.child(i, 1)
        var ty = ""
        var mode = ""
        const explicit = self.kind(value) == "Type"
        if explicit {
            ty = self.annotation(value)
            mode = self.modes.get(value)
            value = self.child(i, 2)
        }
        if value >= 0 {
            if self.kind(value) == "Closure" {
                const mutable = self.kind(i) == "Var"
                const actual = self.closure(value, mutable)
                const converted = self.coerce(value, actual, ty.clone())
                if ty != "" && converted != ty { self.fail(value, "closure signature mismatch") }
                ty = converted
            } else {
                const actual = self.expect(value, ty.clone())
                if ty == "" { ty = actual }
            }
            const source_mode = self.modes.get(value)
            if explicit && source_mode != mode && (mode != "" || self.kind(value) == "Unary.Ref" || self.kind(value) == "Unary.Mut") {
                self.fail(value, "reference mode mismatch")
            }
            if self.kind(value) != "Id" { mode = source_mode }
        }
        if ty == "void" { self.fail(i, "cannot bind void") }
        self.bind(name, i, ty, mode, value >= 0)
    }
    declare assignment(ref mut self, i:int) {
        const lhs = self.child(i, 0)
        const rhs = self.child(i, 1)
        const compound = self.kind(i) != "Assign"
        if self.kind(lhs) == "Unary.Star" {
            if compound { self.fail(lhs, "expected plain pointer assignment"); return }
            const address = self.child(lhs, 0)
            const ptr = self.raw_address(lhs, address)
            if container.family(ptr.clone()) != "$ptrmut" { self.fail(lhs, "cannot write through a const pointer"); return }
            const element = ffi.element(ptr)
            self.mark(lhs, element.clone())
            self.expect(rhs, element)
            if self.kind(rhs) == "Unary.Ref" || self.kind(rhs) == "Unary.Mut" { self.fail(rhs, "expected owned stored value") }
            return
        }
        var ty = ""
        var partial = -1
        const base = self.field_base(lhs)
        if self.kind(lhs) == "Id" { ty = self.resolve(lhs, compound) }
        else { if !compound && self.kind(lhs) == "Field" && base >= 0 {
            const field = self.member(lhs, true)
            if field < 0 { return }
            ty = self.types.get(lhs)
            const root = self.targets.get(base)
            if root >= 0 && !self.ready.get(root) { partial = root }
        } else { ty = self.expr(lhs, "") } }
        if self.problem >= 0 { return }
        const rebinding = self.kind(lhs) == "Id" && (self.kind(rhs) == "Unary.Ref" || self.kind(rhs) == "Unary.Mut")
        if rebinding && self.kind(self.targets.get(lhs)) != "Var" { self.fail(lhs, "assignment to immutable binding"); return }
        if !rebinding && !self.writable(lhs) { self.fail(lhs, "assignment to immutable binding"); return }
        if compound && !numeric(ref ty) { self.fail(lhs, "compound assignment requires numeric operands") }
        self.expect(rhs, ty)
        if self.kind(lhs) == "Index" && container.heap(self.types.get(self.child(lhs, 0))) && self.modes.get(lhs) != self.modes.get(rhs) {
            self.fail(rhs, "container payload reference mode mismatch")
        }
        if self.kind(rhs) == "Unary.Ref" || self.kind(rhs) == "Unary.Mut" {
            if compound || self.modes.get(lhs) != self.modes.get(rhs) { self.fail(rhs, "reference assignment mismatch") }
        }
        if partial >= 0 { self.initialize_field(partial, lhs) }
        if self.kind(lhs) == "Id" {
            const decl = self.targets.get(lhs)
            if self.kind(decl) != "Capture" && !self.ready.get(decl) { self.initialize_field(decl, lhs) }
        }
    }
    declare block(ref mut self, i:int):boolean {
        const saved = self.locals.len()
        var exits = false
        for j in 0..self.count(i) {
            if self.problem >= 0 { break }
            const stmt = self.child(i, j)
            if self.statement(stmt) { exits = true }
        }
        self.leave(saved)
        return exits
    }
    declare branch(ref mut self, i:int):boolean {
        const condition = self.child(i, 0)
        self.expect(condition, "boolean")
        -- A path ending in return does not reach the join. Otherwise every
        -- incoming path must have initialized the binding.
        const fields_before = self.initialized_fields.clone()
        const before = self.ready.clone()
        const yes = self.child(i, 1)
        const no = self.child(i, 2)
        const yes_exits = self.block(yes)
        const fields_after = self.initialized_fields.clone()
        const after = self.ready.clone()
        self.initialized_fields = fields_before
        self.ready = before
        const no_exits = self.block(no)
        if !yes_exits {
            if no_exits { self.initialized_fields = fields_after }
            else { self.initialized_fields = common_fields(ref fields_after, ref self.initialized_fields) }
            for j in 0..self.locals.len() {
                const local = self.locals.borrow(j)
                const initialized = after.get(local.node) && (no_exits || self.ready.get(local.node))
                self.ready.set(local.node, initialized)
            }
        }
        return yes_exits && no_exits
    }
    declare generated(ref mut self, site:int, kind:string, text:string, children:List<int>):int {
        var node = self.nodes.get(site)
        node.kind = kind
        node.text = text
        node.children = children
        node.global_name = ""
        const id = self.nodes.len()
        self.nodes.push(node)
        self.types.push("")
        self.targets.push(-1)
        self.parents.push(-1)
        self.modes.push("")
        self.ready.push(false)
        return id
    }
    -- Mutable cursors lend a fresh element on each successful advance.
    -- Only rewrite compiler-generated loops, never an explicit next call.
    declare iterator(ref mut self, i:int) {
        const choose = self.child(self.child(i, 0), 0)
        const call = self.child(choose, 0)
        const field = self.child(call, 0)
        const cursor = self.child(field, 0)
        const name = self.text(cursor)
        const local = self.local(name.clone())
        if local < 0 { return }
        const family = container.family(self.types.get(local))
        if family == "" || self.global("{family}.next") >= 0 { return }
        if self.global("{family}.advance") < 0 || self.global("{family}.current") < 0 { return }
        const method = self.child(field, 1)
        var advance = self.nodes.get(method)
        advance.text = "advance"
        self.nodes.set(method, advance)
        const arm = self.child(choose, 1)
        const id = self.child(arm, 1)
        const body = self.child(arm, 2)
        const item = self.text(id)
        const receiver = self.generated(cursor, "Id", name, List<int>.new())
        const current = self.generated(i, "Id", "current", List<int>.new())
        const access = self.generated(i, "Field", "", [receiver, current])
        const value = self.generated(i, "Call", "", [access])
        const bind = self.generated(i, "Const", item, [id, value])
        const block = self.generated(i, "Block", "", [bind, body])
        var statement = self.nodes.get(i)
        statement.kind = "While"
        statement.children = [call, block]
        self.nodes.set(i, statement)
    }
    declare repeat(ref mut self, i:int) {
        if self.text(i) == "$iterator" { self.iterator(i) }
        const saved = self.locals.len()
        const fields_before = self.initialized_fields.clone()
        const before = self.ready.clone()
        const a = self.child(i, 0)
        if self.kind(i) == "While" { self.expect(a, "boolean") }
        if self.kind(i) == "For" {
            if self.count(i) != 4 { self.fail(i, "expected integer range"); return }
            const lo = self.child(i, 1)
            const hi = self.child(i, 2)
            self.expect(lo, "int")
            self.expect(hi, "int")
            const name = self.text(a)
            self.bind(name, a, "int", "", true)
        }
        self.loops += 1
        const body = self.last(i)
        self.block(body)
        self.loops -= 1
        self.initialized_fields = fields_before
        self.ready = before
        self.leave(saved)
    }
    declare breaks_loop(ref self, i:int):boolean {
        const k = self.kind(i)
        if k == "Break" { return true }
        if k == "For" || k == "Loop" || k == "While" || k == "Closure" { return false }
        for j in 0..self.count(i) {
            if self.breaks_loop(self.child(i, j)) { return true }
        }
        return false
    }
    declare statement(ref mut self, i:int):boolean {
        const k = self.kind(i)
        const a = self.child(i, 0)
        if k == "Block" { return self.block(i) }
        if k == "Unsafe" {
            const outer = self.unsafe_block
            self.unsafe_block = true
            const exits = self.block(a)
            self.unsafe_block = outer
            return exits
        }
        if k == "Const" || k == "Var" { self.binding(i); return false }
        if k == "Assign" || k == "AddAssign" || k == "SubAssign" || k == "MulAssign" || k == "DivAssign" || k == "RemAssign" {
            self.assignment(i)
            return false
        }
        if k == "If" { return self.branch(i) }
        if k == "Match" { return self.matching(i) }
        if k == "For" || k == "While" || k == "Loop" { self.repeat(i); return k == "Loop" && !self.breaks_loop(a) }
        if k == "Break" || k == "Continue" {
            if self.loops == 0 { self.fail(i, "jump outside loop") }
            return false
        }
        if k == "Return" {
            const expected = self.returns.clone()
            if a < 0 {
                if expected != "void" { self.fail(i, "missing return value") }
            } else {
                if expected == "void" { self.fail(a, "unexpected return value") }
                self.expect(a, expected)
                if self.return_mode != "" || self.kind(a) == "Unary.Ref" || self.kind(a) == "Unary.Mut" {
                    var actual = self.modes.get(a)
                    if actual == "" && self.kind(a) == "Field" {
                        var base = self.child(a, 0)
                        while self.kind(base) == "Field" { base = self.child(base, 0) }
                        actual = self.modes.get(base)
                    }
                    if actual != self.return_mode { self.fail(a, "reference return mismatch") }
                }
            }
            return true
        }
        if k == "Expression" { return self.expr(a, "") == "never" }
        if k == "Proof" {
            self.in_contract = true
            const conditions = self.count(i) - 1
            for n in 0..conditions {
                const condition = self.child(i, n)
                self.expect(condition, "boolean")
            }
            self.in_contract = false
            const fields_saved = self.initialized_fields.clone()
            const saved = self.ready.clone()
            const handler = self.last(i)
            self.block(handler)
            self.initialized_fields = fields_saved
            self.ready = saved
            return false
        }
        self.fail(i, "unsupported statement {k}")
        return false
    }
    declare body(ref mut self, i:int) {
        self.scope = i
        self.returns = self.types.get(i)
        self.return_mode = self.modes.get(i)
        if self.kind(i) == "Test" { self.returns = "void" }
        for j in 0..self.count(i) {
            const p = self.child(i, j)
            if self.kind(p) != "Parameter" { continue }
            const name = self.text(p)
            const ty = self.types.get(p)
            const mode = self.modes.get(p)
            self.bind(name, p, ty, mode, true)
        }
        const block = self.last(i)
        const returns = self.block(block)
        if !returns && self.returns != "void" { self.fail(i, "missing return on some path") }
        self.leave(0)
    }
    declare pub run(ref mut self) {
        const root = self.nodes.len() - 1
        for n in 0..self.nodes.len() {
            self.types.push("")
            self.modes.push("")
            self.targets.push(-1)
            self.ready.push(false)
            self.parents.push(-1)
        }
        self.declarations(root)
        if self.problem >= 0 { return }
        for pos in 0..root {
            if self.kind(pos) != "RecordDecl" { continue }
            const name = self.text(pos)
            if self.global("{name}.drop") < 0 { continue }
            for j in 1..self.count(pos) {
                const member = self.child(pos, j)
                if self.kind(member) == "Member" && self.modes.get(member) != "" { self.fail(member, "custom destructors require owned fields"); return }
            }
        }
        -- Validate flat records only after every field and drop method is known.
        for j in 0..self.count(root) {
            const id = self.child(root, j)
            if self.kind(id) == "Foreign" { self.abi_signature(id, id, true) }
            if self.problem >= 0 { return }
        }
        match traits.validate(ref self.nodes, ref self.types, ref self.modes, ref self.claims) {
            case Some(e) {
                for idx in 0..self.nodes.len() {
                    const n = self.nodes.borrow(idx)
                    if n.start == e.start && n.end == e.end { self.problem = idx; break }
                }
                self.message = e.message
                return
            }
            case None {}
        }
        for j in 0..self.count(root) {
            if self.problem >= 0 { return }
            const i = self.child(root, j)
            const k = self.kind(i)
            if k == "Function" || k == "Test" {
                if self.arity(i) == 0 { self.layouts(i); self.body(i) }
                continue
            }
            if (k == "RecordDecl" || k == "Enum") && self.arity(i) == 0 { self.layouts(i) }
            if k == "Impl" || k == "RecordDecl" {
                self.owner = self.text(i)
                for n in 1..self.count(i) {
                    const member = self.child(i, n)
                    if self.kind(member) == "Method" && self.arity(member) == 0 { self.body(member) }
                    if self.kind(member) == "Member" && self.count(member) > 2 && self.arity(i) == 0 {
                        const value = self.child(member, 2)
                        const ty = self.types.get(member)
                        self.expect(value, ty)
                    }
                }
                self.owner = ""
            }
        }
        var cursor = 0
        while cursor < self.instances.len() && self.problem < 0 {
            const job = self.instances.get(cursor)
            cursor += 1
            self.owner = job.owner
            self.level = job.level
            while self.ready.len() < self.nodes.len() { self.ready.push(false) }
            self.layouts(job.node)
            if self.problem >= 0 { return }
            if self.kind(job.node) == "Function" || self.kind(job.node) == "Method" {
                self.body(job.node)
            }
            if self.kind(job.node) == "RecordDecl" {
                -- Include every method of a reachable layout, including
                -- separate impls and implicit destructor calls.
                const args = container.arguments(self.text(job.node), self.arity(job.template))
                for j in 0..root {
                    if self.parents.get(j) == job.template && self.kind(j) == "Method" {
                        self.specialize(j, ref args, job.node)
                    }
                }
                for j in 1..self.count(job.node) {
                    const field = self.child(job.node, j)
                    if self.kind(field) == "Member" && self.count(field) > 2 {
                        const value = self.child(field, 2)
                        const ty = self.types.get(field)
                        self.expect(value, ty)
                    }
                }
            }
        }
        if self.problem < 0 { self.validate_dispatch() }
        -- Only concrete bodies participate in MIR and lifetime analysis.
        for i in 0..root {
            const k = self.kind(i)
            if k != "Function" && k != "Method" { continue }
            if self.arity(i) == 0 && self.kind(self.parents.get(i)) != "Trait" { continue }
            var template = self.nodes.get(i)
            template.kind = "Template"
            self.nodes.set(i, template)
        }
        if self.nodes.len() > root + 1 {
            var module = self.nodes.get(root)
            var original = self.nodes.get(root)
            original.kind = "Source"
            self.nodes.set(root, original)
            for j in 0..self.instances.len() {
                const inst = self.instances.borrow(j)
                module.children.push(inst.node)
            }
            self.nodes.push(module)
            self.types.push("")
            self.modes.push("")
            self.targets.push(-1)
        }
    }
}

pub declare parameters(m:ref Module, decl:int):List<string> {
    const node = m.nodes.borrow(decl)
    var params = List<string>.new()
    for j in 0..node.children.len() {
        const arg = m.nodes.borrow(node.children.get(j))
        if arg.kind == "TypeParam" || arg.kind == "InstanceParam" { params.push(arg.text.clone()) }
    }
    return params
}

pub declare check_file(file:ref string):Result<Module,parser.Diagnostic> {
    const nodes = modules.load(ref file)?
    return check_nodes(nodes)
}

declare pub check(source:ref string):Result<Module,parser.Diagnostic> {
    const nodes = ast.executable(ref source)?
    return check_nodes(nodes)
}

declare check_nodes(nodes:List<ast.Node>):Result<Module,parser.Diagnostic> {
    const claims = traits.collect(ref nodes)?
    var c = Checker {
        dispatch:List<Target>.new()
        captures:List<int>.new()
        frames:List<Frame>.new()
        parents:List<int>.new()
        claims:claims
        instances:List<Instance>.new()
        level:0
        nodes:nodes
        types:List<string>.new()
        targets:List<int>.new()
        modes:List<string>.new()
        symbols:List<Symbol>.new()
        locals:List<Symbol>.new()
        ready:List<boolean>.new()
        initialized_fields:List<string>.new()
        scope:-1
        owner:""
        returns:"void"
        return_mode:""
        depth:0
        loops:0
        unsafe_block:false
        in_contract:false
        problem:-1
        message:""
    }
    c.run()
    if c.problem >= 0 {
        const site = c.nodes.borrow(c.problem)
        if site.file != "" { return Err(parser.Diagnostic { message:"{site.file}: {c.message}"; start:site.start; end:site.end }) }
        return Err(parser.Diagnostic { message:c.message; start:site.start; end:site.end })
    }
    var destructors = List<int>.new()
    for j in 0..c.nodes.len() {
        const node = c.nodes.borrow(j)
        if node.kind == "Method" && node.text == "drop" { destructors.push(j) }
    }
    return Ok(Module { destructors:destructors; dispatch:c.dispatch; captures:c.captures; nodes:c.nodes; types:c.types; targets:c.targets; modes:c.modes })
}

-- At a join, intersect parent and child writes at the narrower path.
declare covers_field(path:string, base:string):boolean {
    const a = bytes.from_utf8(ref path)
    const b = bytes.from_utf8(ref base)
    if b.len() > a.len() { return false }
    for i in 0..b.len() { if a.get(i) != b.get(i) { return false } }
    return a.len() == b.len() || a.get(b.len()) == 46
}

declare common_fields(left:ref List<string>, right:ref List<string>):List<string> {
    var shared = List<string>.new()
    for i in 0..left.len() {
        const key = left.get(i)
        for j in 0..right.len() {
            const other = right.get(j)
            if covers_field(key.clone(), other.clone()) { shared.push(key.clone()); break }
            if covers_field(other.clone(), key.clone()) && container.position(ref shared, other.clone()) < 0 { shared.push(other) }
        }
    }
    return shared
}

declare valid_format(spec:ref string, ty:ref string):boolean {
    const raw = bytes.from_utf8(ref spec)
    const number = numeric(ref ty)
    if !number && ty != "char" && ty != "string" && ty != "boolean" { return false }
    if raw.len() == 0 { return true }
    if raw.get(0) == 48 && !number { return false }
    var digits = 0
    var precision = false
    var empty = false
    for i in 0..raw.len() {
        const c = raw.get(i)
        if c >= 48 && c <= 57 {
            digits = digits * 10 + (c as int) - 48
            if digits > 4096 || (precision && digits > 64) { return false }
            empty = false
        } else {
            if c == 46 && !precision && (ty == "number" || ty == "f32") {
                precision = true
                empty = true
                digits = 0
                continue
            }
            if i + 1 != raw.len() || empty { return false }
            if c == 120 || c == 88 || c == 98 || c == 111 || c == 100 { return integer(ref ty) }
            return (c == 102 || c == 101 || c == 69) && (ty == "number" || ty == "f32")
        }
    }
    return !empty
}
