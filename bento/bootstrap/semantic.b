@bake(container)
@bake(ast)
@bake(parser)
@bake(std.bytes)

-- All side tables use the same indices as nodes. A target of -1 means
-- there is no source declaration (including built-in operations).
pub struct Module {
    pub nodes:List<ast.Node>
    pub types:List<string>
    pub targets:List<int>
    pub modes:List<string>
}

struct Symbol {
    pub name:string
    pub node:int
}

struct Checker {
    pub nodes:List<ast.Node>
    pub types:List<string>
    pub targets:List<int>
    pub modes:List<string>
    pub symbols:List<Symbol>
    pub locals:List<Symbol>
    pub ready:List<boolean>
    pub scope:int
    pub owner:string
    pub returns:string
    pub return_mode:string
    pub depth:int
    pub loops:int
    pub in_contract:boolean
    pub problem:int
    pub message:string
}

declare integer(t:ref string):boolean {
    return t == "int" || t == "i8" || t == "i16" || t == "i32" || t == "i128" || t == "u8" || t == "u16" || t == "u32" || t == "u64" || t == "u128" || t == "usize" || t == "isize"
}
declare numeric(t:ref string):boolean {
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
        if self.local(name.clone()) >= 0 { self.fail(i, "duplicate binding '{name}'"); return }
        self.locals.push(Symbol { name:name; node:i })
        self.targets.set(i, i)
        self.types.set(i, ty)
        self.modes.set(i, mode)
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
            if k == "Function" || k == "RecordDecl" || k == "Enum" {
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
    declare params(ref self, decl:int):List<string> {
        var names = List<string>.new()
        for j in 1..self.count(decl) {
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
        const base = self.text(self.child(i, 0))
        if base == "Option" || base == "Result" || base == "List" || base == "Box" {
            var arity = 2
            if base == "Result" { arity = 3 }
            if self.count(i) != arity { self.fail(i, "invalid type arguments"); return "" }
            var key = "{base}<"
            for j in 1..arity {
                const inner = self.child(i, j)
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
        if name == "Self" { name = self.owner.clone() }
        if numeric(ref name) || name == "string" || name == "boolean" || name == "char" || name == "void" {
            return self.mark(i, name)
        }
        const parameters = self.params(self.scope)
        if container.position(ref parameters, name.clone()) >= 0 { return self.mark(i, name) }
        const generic = self.global(base.clone())
        if self.kind(generic) == "RecordDecl" {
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
                if self.count(arg) == 1 {
                    const param = self.nodes.borrow(arg)
                    self.modes.set(arg, param.mode.clone())
                    if self.owner == "" || j != 1 { self.fail(arg, "invalid receiver"); return }
                    const owner = self.owner.clone()
                    self.mark(arg, owner)
                } else {
                    const spec = self.child(arg, 1)
                    const value = self.annotation(spec)
                    if value == "void" { self.fail(spec, "void parameter") }
                    self.mark(arg, value)
                    const saved_modes = self.modes.get(spec)
                    self.modes.set(arg, saved_modes)
                }
                continue
            }
            if k == "Type" {
                if j + 2 != self.count(i) { self.fail(arg, "unexpected signature type"); return }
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
        for j in 0..self.count(root) {
            if self.problem >= 0 { return }
            const i = self.child(root, j)
            const k = self.kind(i)
            if k == "Function" {
                if self.text(i) == "main" && self.count(i) != 2 {
                    self.fail(i, "expected declare main()")
                    return
                }
                self.signature(i)
                continue
            }
            if k != "Impl" && k != "RecordDecl" && k != "Enum" { continue }
            const owner = self.text(i)
            if self.kind(self.global(owner.clone())) != "RecordDecl" && k != "Enum" {
                self.fail(i, "unknown implementation target '{owner}'")
                return
            }
            self.owner = owner.clone()
            self.mark(i, owner.clone())
            const id = self.child(i, 0)
            const target = self.global(owner.clone())
            self.link(id, target)
            for n in 1..self.count(i) {
                const member = self.child(i, n)
                const name = self.text(member)
                const tag = self.kind(member)
                if tag == "Id" { continue }
                if tag == "TypeParam" { continue }
                self.define("{owner}.{name}", member)
                if tag == "Method" { self.signature(member); continue }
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
        const decl = self.global(ty.clone())
        const family = container.family(ty.clone())
        const builtin = family == "Option" || family == "Result"
        if !builtin && self.kind(decl) != "Enum" { self.fail(subject, "expected enum"); return false }
        var variants = self.count(decl) - 1
        if builtin { variants = 2 }
        const saved = self.locals.len()
        const before = self.ready.clone()
        var seen = List<int>.new()
        var wildcard = false
        var exits = true
        var merged = self.ready.clone()
        var first = true
        for n in 1..self.count(i) {
            const arm = self.child(i, n)
            const label = self.child(arm, 0)
            const name = self.text(label)
            if wildcard { self.fail(label, "unreachable case"); return false }
            if name == "_" {
                wildcard = true
                if self.count(arm) != 2 { self.fail(arm, "wildcard takes no bindings"); return false }
            } else {
                var target = self.global("{ty}.{name}")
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
                    self.link(label, target)
                    fields = self.count(target) - 1
                }
                if self.count(arm) != fields + 2 { self.fail(arm, "variant arity mismatch"); return false }
                for j in 1..fields + 1 {
                    const id = self.child(arm, j)
                    const key = self.text(id)
                    var value = ""
                    var mode = ""
                    if builtin {
                        const inner = container.slot(ty.clone(), target)
                        value = inner.0
                        mode = inner.1
                    } else {
                        value = self.types.get(self.child(target, j))
                    }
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
                first = false
            }
            self.leave(saved)
            self.ready = before.clone()
        }
        if !wildcard && seen.len() != variants { self.fail(i, "non-exhaustive match") }
        self.ready = merged
        return exits
    }
    declare expect(ref mut self, i:int, expected:string):string {
        const actual = self.expr(i, expected.clone())
        if expected != "" && actual != expected && actual != "never" {
            self.fail(i, "expected {expected}, found {actual}")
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
        const mode = self.modes.get(decl)
        return mode == "mut" || (self.kind(decl) == "Var" && mode != "ref")
    }
    declare resolve(ref mut self, i:int, read:boolean):string {
        const name = self.text(i)
        const decl = self.local(name.clone())
        if decl < 0 { self.fail(i, "unknown binding '{name}'"); return "" }
        if read && !self.ready.get(decl) { self.fail(i, "uninitialized binding '{name}'") }
        self.link(i, decl)
        return self.types.get(decl)
    }
    declare member(ref mut self, i:int):int {
        const base = self.child(i, 0)
        const field = self.child(i, 1)
        const name = self.text(field)
        const prefix = self.text(base)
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
        const full = self.expr(base, "")
        var owner = container.family(full.clone())
        if owner == "" { owner = full.clone() }
        const decl = self.global("{owner}.{name}")
        if self.kind(decl) != "Member" { self.fail(field, "unknown member '{owner}.{name}'"); return -1 }
        self.link(field, decl)
        self.link(i, decl)
        const formal = self.params(self.global(owner))
        const args = container.arguments(full, formal.len())
        const ty = container.substitute(self.types.get(decl), ref formal, ref args)
        self.mark(i, ty)
        return decl
    }
    declare record(ref mut self, i:int, hint:string):string {
        const id = self.child(i, 0)
        var name = self.text(id)
        if name == "Self" { name = self.owner.clone() }
        const decl = self.global(name.clone())
        if self.kind(decl) != "RecordDecl" { self.fail(id, "unknown record '{name}'"); return "" }
        self.link(id, decl)
        self.link(i, decl)
        const formal = self.params(decl)
        var args = container.arguments(hint, formal.len())
        var seen = List<int>.new()
        var j = 1
        while j < self.count(i) {
            const field = self.child(i, j)
            const value = self.child(i, j + 1)
            const key = self.text(field)
            const target = self.global("{name}.{key}")
            if self.kind(target) != "Member" { self.fail(field, "unknown field '{key}'"); return "" }
            for n in 0..seen.len() {
                if seen.get(n) == target { self.fail(field, "duplicate field '{key}'"); return "" }
            }
            seen.push(target)
            self.link(field, target)
            const ty = self.types.get(target)
            const pos = container.position(ref formal, ty.clone())
            if pos >= 0 && args.get(pos) == "" {
                const inferred = self.expr(value, "")
                args.set(pos, inferred)
            } else {
                const expected = container.substitute(ty, ref formal, ref args)
                self.expect(value, expected)
            }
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
        return container.apply(name, ref args)
    }
    declare builtin(ref mut self, i:int, name:string):string {
        const argc = self.count(i) - 1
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
        if ty == "void" { self.fail(arg, "cannot print void") }
        return "void"
    }
    declare call(ref mut self, i:int):string {
        const callee = self.child(i, 0)
        var name = self.text(callee)
        var receiver = -1
        if self.kind(callee) == "Id" && self.local(name.clone()) >= 0 {
            self.fail(callee, "binding '{name}' is not callable")
            return ""
        }
        if self.kind(callee) == "Field" {
            const base = self.child(callee, 0)
            const field = self.child(callee, 1)
            const method = self.text(field)
            const prefix = self.text(base)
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
            if self.kind(base) == "Id" && self.local(prefix) < 0 && item >= 0 {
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
                name = "{ty}.{method}"
            }
        }
        var target = self.global(name.clone())
        if target < 0 { target = self.variant(name.clone()) }
        if target < 0 && (name == "panic" || name == "assert" || name == "assert_eq" || name == "assert_ne") {
            return self.builtin(i, name)
        }
        if self.kind(target) != "Function" && self.kind(target) != "Method" && self.kind(target) != "Variant" {
            self.fail(callee, "unknown function '{name}'")
            return ""
        }
        self.link(callee, target)
        if self.kind(callee) == "Field" {
            const field = self.child(callee, 1)
            self.link(field, target)
        }
        const formal = self.params(target)
        var args = container.arguments("", formal.len())
        var pos = 1
        for n in 1..self.count(target) {
            const param = self.child(target, n)
            if self.kind(param) != "Parameter" { continue }
            const expected = self.types.get(param)
            const mode = self.modes.get(param)
            if self.count(param) == 1 {
                if receiver < 0 { self.fail(i, "missing receiver"); return "" }
                if mode == "mut" && !self.writable(receiver) { self.fail(receiver, "mutable receiver required") }
                receiver = -1
                continue
            }
            const arg = self.child(i, pos)
            if arg < 0 { self.fail(i, "too few arguments to '{name}'"); return "" }
            if formal.len() > 0 {
                const actual = self.expr(arg, "")
                if !container.unify(expected, actual, ref formal, ref mut args) { self.fail(arg, "generic argument mismatch") }
            } else { self.expect(arg, expected) }
            const passed = self.kind(arg)
            if mode == "mut" && passed != "Unary.Mut" { self.fail(arg, "expected ref mut argument") }
            if mode == "ref" && passed != "Unary.Ref" { self.fail(arg, "expected ref argument") }
            if mode == "" && (passed == "Unary.Ref" || passed == "Unary.Mut") { self.fail(arg, "expected owned argument") }
            pos += 1
        }
        if receiver >= 0 { self.fail(i, "unexpected receiver") }
        if pos != self.count(i) { self.fail(i, "too many arguments to '{name}'") }
        self.link(i, target)
        for j in 0..args.len() { if args.get(j) == "" { self.fail(i, "cannot infer type argument") } }
        return container.substitute(self.types.get(target), ref formal, ref args)
    }
    declare binary(ref mut self, i:int, op:string, hint:string):string {
        const a = self.child(i, 0)
        const b = self.child(i, 1)
        if op == "Binary.As" {
            const from = self.expr(a, "")
            const to = self.annotation(b)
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
        if equal && (numeric(ref left) || left == "string" || left == "char" || left == "boolean") { return "boolean" }
        if order && (numeric(ref left) || left == "char") { return "boolean" }
        const arithmetic = op == "Binary.Plus" || op == "Binary.Minus" || op == "Binary.Star" || op == "Binary.Slash" || op == "Binary.Percent"
        if !integer(ref left) && !(arithmetic && numeric(ref left)) { self.fail(i, "invalid operands for {op}: {left}") }
        return left
    }
    declare expr(ref mut self, i:int, hint:string):string {
        if self.problem >= 0 { return "" }
        if self.depth >= 128 { self.fail(i, "expression nesting limit exceeded"); return "" }
        self.depth += 1
        const value = self.infer(i, hint)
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
        if k == "Text" {
            for n in 0..self.count(i) {
                const field = self.child(i, n)
                const inner = self.child(field, 0)
                if inner >= 0 { self.expr(inner, "") }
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
            return self.resolve(i, true)
        }
        if k == "Call" {
            const name = self.text(a)
            if (name == "Some" || name == "Ok" || name == "Err") && self.global(name.clone()) < 0 && self.variant(name.clone()) < 0 {
                return self.constructor(i, name, hint)
            }
            return self.call(i)
        }
        if k == "Record" { return self.record(i, hint) }
        if k == "Array" || k == "Tuple" { return self.aggregate(i, k == "Array", hint) }
        if k == "Index" { return self.project(i, true) }
        if k == "Field" {
            if self.kind(self.child(i, 1)) == "Number" { return self.project(i, false) }
            const decl = self.member(i)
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
            const actual = self.expect(value, ty.clone())
            if ty == "" { ty = actual }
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
        var ty = ""
        if self.kind(lhs) == "Id" { ty = self.resolve(lhs, compound) } else { ty = self.expr(lhs, "") }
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
        if self.kind(lhs) == "Id" {
            const decl = self.targets.get(lhs)
            self.ready.set(decl, true)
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
        const before = self.ready.clone()
        const yes = self.child(i, 1)
        const no = self.child(i, 2)
        const yes_exits = self.block(yes)
        const after = self.ready.clone()
        self.ready = before
        const no_exits = self.block(no)
        if !yes_exits {
            for j in 0..self.locals.len() {
                const local = self.locals.borrow(j)
                const initialized = after.get(local.node) && (no_exits || self.ready.get(local.node))
                self.ready.set(local.node, initialized)
            }
        }
        return yes_exits && no_exits
    }
    declare repeat(ref mut self, i:int) {
        const saved = self.locals.len()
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
        self.ready = before
        self.leave(saved)
    }
    declare statement(ref mut self, i:int):boolean {
        const k = self.kind(i)
        const a = self.child(i, 0)
        if k == "Block" { return self.block(i) }
        if k == "Const" || k == "Var" { self.binding(i); return false }
        if k == "Assign" || k == "AddAssign" || k == "SubAssign" || k == "MulAssign" || k == "DivAssign" || k == "RemAssign" {
            self.assignment(i)
            return false
        }
        if k == "If" { return self.branch(i) }
        if k == "Match" { return self.matching(i) }
        if k == "For" || k == "While" || k == "Loop" { self.repeat(i); return false }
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
                    if self.modes.get(a) != self.return_mode { self.fail(a, "reference return mismatch") }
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
            const saved = self.ready.clone()
            const handler = self.last(i)
            self.block(handler)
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
        }
        self.declarations(root)
        for j in 0..self.count(root) {
            if self.problem >= 0 { return }
            const i = self.child(root, j)
            const k = self.kind(i)
            if k == "Function" || k == "Test" { self.body(i); continue }
            if k == "Impl" || k == "RecordDecl" {
                self.owner = self.text(i)
                for n in 1..self.count(i) {
                    const member = self.child(i, n)
                    if self.kind(member) == "Method" { self.body(member) }
                    if self.kind(member) == "Member" && self.count(member) > 2 {
                        const value = self.child(member, 2)
                        const ty = self.types.get(member)
                        self.expect(value, ty)
                    }
                }
                self.owner = ""
            }
        }
    }
}

pub declare parameters(m:ref Module, decl:int):List<string> {
    const node = m.nodes.borrow(decl)
    var params = List<string>.new()
    for j in 0..node.children.len() {
        const arg = m.nodes.borrow(node.children.get(j))
        if arg.kind == "TypeParam" { params.push(arg.text.clone()) }
    }
    return params
}

declare pub check(source:ref string):Result<Module,parser.Diagnostic> {
    const nodes = ast.lower(ref source)?
    var c = Checker {
        nodes:nodes
        types:List<string>.new()
        targets:List<int>.new()
        modes:List<string>.new()
        symbols:List<Symbol>.new()
        locals:List<Symbol>.new()
        ready:List<boolean>.new()
        scope:-1
        owner:""
        returns:"void"
        return_mode:""
        depth:0
        loops:0
        in_contract:false
        problem:-1
        message:""
    }
    c.run()
    if c.problem >= 0 {
        const site = c.nodes.borrow(c.problem)
        return Err(parser.Diagnostic { message:c.message; start:site.start; end:site.end })
    }
    return Ok(Module { nodes:c.nodes; types:c.types; targets:c.targets; modes:c.modes })
}
