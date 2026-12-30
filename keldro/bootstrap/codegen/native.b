@bake(std.bytes)
@bake("../syntax/ast.b")
@bake("../backend/clif.b")
@bake("../semantic/semantic.b")
@bake("../mir/mir.b")

-- Source node numbers index a frame of eight-byte scalar slots. A separate
-- block for each reachable MIR vertex keeps joins independent of emission order.
struct Body {
    pub varcode:string
    pub serial:int
}
impl Body {
    declare pub binary(ref mut self, inst:string, a:int, b:int):int {
        if inst == "sadd_overflow" || inst == "smul_overflow" || inst == "ssub_overflow" {
            const v = self.serial
            const flag = v + 1
            self.serial += 2
            self.line(" v{v}, v{flag} = {inst} v{a}, v{b}")
            self.line(" trapnz v{flag}, int_ovf")
            return v
        }
        return self.value("{inst} v{a}, v{b}")
    }
    declare pub line(ref mut self, text:string) {
        self.varcode = "{self.varcode}{text}\n"
    }
    declare pub value(ref mut self, text:string):int {
        const id = self.serial
        self.serial += 1
        self.line(" v{id} = {text}")
        return id
    }
    declare pub load(ref mut self, node:int):int {
        const offset = node * 8
        return self.value("stack_load.i64 ss0+{offset}")
    }
    declare pub save(ref mut self, node:int, id:int) {
        const offset = node * 8
        self.line(" stack_store v{id}, ss0+{offset}")
    }
}

declare scalar(ty:string):boolean {
    return ty == "int" || ty == "boolean" || ty == "string"
}
declare signature(m:ref semantic.Module, site:int):Result<string,string> {
    const f = m.nodes.borrow(site)
    if f.kind != "Function" { return Err("unsupported native body {f.kind} at {f.start}") }
    var args = ""
    for j in 0..f.children.len() {
        const id = f.children.get(j)
        const arg = m.nodes.borrow(id)
        if arg.kind != "Parameter" { continue }
        if !scalar(m.types.get(id)) { return Err("unsupported parameter at {arg.start}") }
        if args != "" { args = "{args}, " }
        args = "{args}i64"
    }
    const ty = m.types.get(site)
    if f.text == "main" {
        if args != "" || ty != "void" { return Err("expected main() returning void") }
        return Ok("() -> i32")
    }
    if ty == "void" { return Ok("({args})") }
    if !scalar(ty.clone()) || m.modes.get(site) != "" { return Err("unsupported return type {ty}") }
    return Ok("({args}) -> i64")
}

declare instruction(kind:string):string {
    if kind == "Binary.Plus" || kind == "AddAssign" { return "sadd_overflow" }
    if kind == "Binary.Minus" || kind == "SubAssign" { return "ssub_overflow" }
    if kind == "Binary.Star" || kind == "MulAssign" { return "smul_overflow" }
    if kind == "Binary.Slash" || kind == "DivAssign" { return "sdiv" }
    if kind == "Binary.Percent" { return "srem" }
    if kind == "Binary.Equal" { return "icmp eq" }
    if kind == "Binary.NotEqual" { return "icmp ne" }
    if kind == "Binary.Less" { return "icmp slt" }
    if kind == "Binary.Greater" { return "icmp sgt" }
    if kind == "Binary.Le" { return "icmp sle" }
    if kind == "Binary.Ge" { return "icmp sge" }
    return ""
}

declare operand(m:ref semantic.Module, i:int):int {
    const node = m.nodes.borrow(i)
    if node.kind == "Unary.Move" || node.kind == "Unary.Ref" || node.kind == "Unary.Mut" { return node.children.get(0) }
    return i
}

declare lower(m:ref semantic.Module, graph:ref List<mir.Op>, entry:int, imports:ref string, ids:ref List<int>):Result<string,string> {
    const start = graph.borrow(entry)
    const f = m.nodes.borrow(start.site)
    const sig = signature(ref m, start.site)?
    const size = m.nodes.len() * 8
    var body = Body { varcode:"function %body{sig} {{\n ss0 = explicit_slot {size}\n{imports}"; serial:0 }
    var params = ""
    for j in 0..f.children.len() {
        const arg = m.nodes.borrow(f.children.get(j))
        if arg.kind != "Parameter" { continue }
        if params != "" { params = "{params}, " }
        params = "{params}v{body.serial}: i64"
        body.serial += 1
    }
    if params != "" { params = "({params})" }
    body.line("block{entry}{params}:")
    var index = 0
    for j in 0..f.children.len() {
        const id = f.children.get(j)
        const arg = m.nodes.borrow(id)
        if arg.kind == "Parameter" { body.save(id, index); index += 1 }
    }
    -- Each possible owner starts empty, including declarations after early returns.
    var before = entry
    while before > 0 {
        before -= 1
        const local = graph.borrow(before)
        if local.kind == "Entry" { break }
        if (local.kind == "Init" || local.kind == "Reserve") && m.types.get(local.root) == "string" {
            const zero = body.value("iconst.i64 0")
            body.save(local.root, zero)
        }
    }
    body.line(" jump block{start.next}")
    var pending = List<int>.new()
    var seen = List<boolean>.new()
    for j in 0..graph.len() { seen.push(false) }
    pending.push(start.next)
    var cursor = 0
    while cursor < pending.len() {
        const pc = pending.get(cursor)
        cursor += 1
        if seen.get(pc) { continue }
        seen.set(pc, true)
        const op = graph.borrow(pc)
        const i = op.site
        const n = m.nodes.borrow(i)
        const ty = m.types.get(i)
        const k = op.kind.clone()
        body.line("block{pc}:")
        if k == "Return" {
            if f.text == "main" {
                const zero = body.value("iconst.i32 0")
                body.line(" return v{zero}")
                continue
            }
            if m.types.get(start.site) == "void" { body.line(" return"); continue }
            if n.kind != "Return" || n.children.len() != 1 { return Err("missing return value at {n.start}") }
            const v = body.load(operand(ref m, n.children.get(0)))
            body.line(" return v{v}")
            continue
        }
        if op.next < 0 { return Err("unsupported terminal {k} at {n.start}") }
        pending.push(op.next)
        if k == "Branch" {
            if n.kind == "Binary.And" || n.kind == "Binary.Or" {
                const left = body.load(n.children.get(0))
                body.save(i, left)
                pending.push(op.other)
                body.line(" brif v{left}, block{op.next}, block{op.other}")
                continue
            }
            if n.kind != "If" && n.kind != "While" { return Err("unsupported branch {n.kind} at {n.start}") }
            const cond = body.load(n.children.get(0))
            pending.push(op.other)
            body.line(" brif v{cond}, block{op.next}, block{op.other}")
            continue
        }
        if k == "Eval" && n.kind == "Str" { body.line(" jump block{op.next}"); continue }
        if k == "Read" || k == "Init" || k == "Write" || k == "Eval" || k == "Move" || k == "Shared" || k == "Exclusive" {
            if !scalar(ty.clone()) || op.path.len() > 0 { return Err("unsupported scalar {ty} at {n.start}") }
        }
        var handled = k == "Jump" || k == "Dead" || k == "Reserve" || k == "Break" || k == "Continue"
        if k == "Logic" {
            const right = body.load(n.children.get(1))
            body.save(i, right)
            handled = true
        }
        if k == "Shared" || k == "Exclusive" {
            const offset = op.root * 8
            var addr = -1
            if m.modes.get(op.root) == "" { addr = body.value("stack_addr.i64 ss0+{offset}") }
            else { addr = body.load(op.root) }
            body.save(i, addr)
            handled = true
        }
        if k == "Read" || k == "Move" {
            var v = body.load(op.root)
            if m.modes.get(op.root) != "" { v = body.value("load.i64 v{v}") }
            body.save(i, v)
            if k == "Move" && ty == "string" {
                const zero = body.value("iconst.i64 0")
                body.save(op.root, zero)
            }
            handled = true
        }
        if k == "DropLive" || k == "DropTemp" {
            var slot = op.root
            if k == "DropTemp" { slot = i }
            if op.path.len() != 0 || m.types.get(slot) != "string" || m.modes.get(slot) != "" {
                return Err("unsupported cleanup at {n.start}")
            }
            const ptr = body.load(slot)
            body.line(" call fn4(v{ptr})")
            const zero = body.value("iconst.i64 0")
            body.save(slot, zero)
            handled = true
        }
        if k == "Init" {
            const v = body.load(operand(ref m, n.children.get(n.children.len() - 1)))
            body.save(op.root, v)
            handled = true
        }
        if k == "Write" {
            const assignment = m.nodes.borrow(op.holder)
            var v = body.load(operand(ref m, assignment.children.get(1)))
            if assignment.kind != "Assign" {
                const inst = instruction(assignment.kind.clone())
                if inst == "" { return Err("unsupported assignment at {n.start}") }
                const old = body.load(i)
                v = body.binary(inst, old, v)
            }
            if m.modes.get(op.root) != "" {
                const ptr = body.load(op.root)
                body.line(" store v{v}, v{ptr}")
            } else { body.save(op.root, v) }
            handled = true
        }
        if k == "Eval" {
            var v = -1
            if n.kind == "Text" {
                const ptr = body.value("global_value.i64 gv{i}")
                v = body.value("call fn3(v{ptr})")
                body.line(" trapz v{v}, user1")
            }
            if n.kind == "Number" { v = body.value("iconst.i64 {n.text}") }
            if n.kind == "True" { v = body.value("iconst.i64 1") }
            if n.kind == "False" { v = body.value("iconst.i64 0") }
            if n.kind == "Unary.Minus" {
                const zero = body.value("iconst.i64 0")
                const operand = body.load(n.children.get(0))
                v = body.binary("ssub_overflow", zero, operand)
            }
            if n.kind == "Unary.Bang" {
                const operand = body.load(n.children.get(0))
                v = body.value("bxor_imm v{operand}, 1")
            }
            const inst = instruction(n.kind.clone())
            if inst != "" {
                const a = body.load(n.children.get(0))
                const b = body.load(n.children.get(1))
                if m.types.get(n.children.get(0)) == "string" {
                    if n.kind != "Binary.Equal" && n.kind != "Binary.NotEqual" { return Err("unsupported string operation at {n.start}") }
                    const cmp = body.value("call fn6(v{a}, v{b})")
                    const zero = body.value("iconst.i32 0")
                    v = body.binary(inst, cmp, zero)
                    const left = m.nodes.borrow(n.children.get(0))
                    const right = m.nodes.borrow(n.children.get(1))
                    if left.kind == "Text" || left.kind == "Call" { body.line(" call fn4(v{a})") }
                    if right.kind == "Text" || right.kind == "Call" { body.line(" call fn4(v{b})") }
                } else { v = body.binary(inst, a, b) }
                if ty == "boolean" { v = body.value("uextend.i64 v{v}") }
            }
            if v < 0 { return Err("unsupported expression {n.kind} at {n.start}") }
            body.save(i, v)
            handled = true
        }
        if k == "Call" {
            const target = m.targets.get(i)
            if target < 0 {
                const head = m.nodes.borrow(n.children.get(0))
                var method = head.text.clone()
                if head.kind == "Field" { const member = m.nodes.borrow(head.children.get(1)); method = member.text.clone() }
                if method == "clone" && ty == "string" && head.kind == "Field" {
                    const v = body.load(head.children.get(0))
                    const copy = body.value("call fn3(v{v})")
                    body.line(" trapz v{copy}, user1")
                    body.save(i, copy)
                } else {
                    if n.children.len() != 2 { return Err("unsupported builtin {method} at {n.start}") }
                    const arg = n.children.get(1)
                    const value = m.nodes.borrow(arg)
                    const v = body.load(arg)
                    if method == "new" && ty == "string" && value.kind == "Text" { body.save(i, v) }
                    else {
                        if method != "println" && method != "$println" { return Err("unsupported builtin {method} at {n.start}") }
                        const input = m.types.get(arg)
                        if input == "int" { body.line(" call fn2(v{v})") }
                        else {
                            if input != "string" { return Err("unsupported print type {input}") }
                            body.value("call fn5(v{v})")
                            if value.kind == "Text" || value.kind == "Call" { body.line(" call fn4(v{v})") }
                        }
                    }
                }
            } else {
                const callee = ids.get(target)
                if callee < 0 { return Err("unresolved call at {n.start}") }
                var args = ""
                for j in 1..n.children.len() {
                    const v = body.load(operand(ref m, n.children.get(j)))
                    if j > 1 { args = "{args}, " }
                    args = "{args}v{v}"
                }
                const call = "call fn{callee}({args})"
                if ty == "void" { body.line(" {call}") }
                else { const v = body.value(call); body.save(i, v) }
            }
            handled = true
        }
        if !handled { return Err("unsupported MIR {k} at {n.start}") }
        body.line(" jump block{op.next}")
    }
    body.line("}}")
    return Ok(body.varcode)
}

declare populate(m:ref semantic.Module, graph:ref List<mir.Op>, h:int):Result<boolean,string> {
    if clif.symbol(h, "putchar", "(i32) -> i32", 1) != 0 { return Err(clif.error()) }
    if clif.symbol(h, "kd_digits", "(i64)", 0) != 1 { return Err(clif.error()) }
    if clif.symbol(h, "kd_print", "(i64)", 0) != 2 { return Err(clif.error()) }
    var imports = " sig0 = (i32) -> i32\n fn0 = u0:0 sig0\n sig1 = (i64)\n fn1 = u0:1 sig1\n fn2 = u0:2 sig1\n"
    -- Unsigned division also handles the magnitude of the minimum signed value.
    const digits = "function %digits(i64) {{{imports}block0(v0: i64):\n v1 = iconst.i64 10\n v2 = udiv v0, v1\n brif v2, block1, block2\nblock1:\n call fn1(v2)\n jump block2\nblock2:\n v3 = urem v0, v1\n v4 = ireduce.i32 v3\n v5 = iadd_imm v4, 48\n v6 = call fn0(v5)\n return\n}}"
    if clif.define(h, 1, digits) < 0 { return Err(clif.error()) }
    const print = "function %print(i64) {{{imports}block0(v0: i64):\n v1 = icmp_imm slt v0, 0\n brif v1, block1, block2(v0)\nblock1:\n v2 = iconst.i32 45\n v3 = call fn0(v2)\n v4 = ineg v0\n jump block2(v4)\nblock2(v5: i64):\n call fn1(v5)\n v6 = iconst.i32 10\n v7 = call fn0(v6)\n return\n}}"
    if clif.define(h, 2, print) < 0 { return Err(clif.error()) }
    if clif.symbol(h, "strdup", "(i64) -> i64", 1) != 3 { return Err(clif.error()) }
    if clif.symbol(h, "free", "(i64)", 1) != 4 { return Err(clif.error()) }
    if clif.symbol(h, "puts", "(i64) -> i32", 1) != 5 { return Err(clif.error()) }
    imports = "{imports} sig3 = (i64) -> i64\n fn3 = u0:3 sig3\n fn4 = u0:4 sig1\n sig5 = (i64) -> i32\n fn5 = u0:5 sig5\n"
    if clif.symbol(h, "strcmp", "(i64, i64) -> i32", 1) != 6 { return Err(clif.error()) }
    imports = "{imports} sig6 = (i64, i64) -> i32\n fn6 = u0:6 sig6\n"
    for j in 0..m.nodes.len() {
        const literal = m.nodes.borrow(j)
        if literal.kind != "Text" { continue }
        const raw = bytes.from_utf8(ref literal.text)
        if literal.children.len() != 0 || raw.len() < 2 { return Err("unsupported interpolation at {literal.start}") }
        for pos in 0..raw.len() { if raw.get(pos) == 92 { return Err("unsupported string escape at {literal.start}") } }
        const data = clif.data(h, "str_{j}", ast.slice(ref raw, 1, raw.len() - 1))
        if data < 0 { return Err(clif.error()) }
        imports = "{imports} gv{j} = symbol u1:{data}\n"
    }
    var ids = List<int>.new()
    for i in 0..m.nodes.len() { ids.push(-1) }
    var found = false
    for pc in 0..graph.len() {
        const op = graph.borrow(pc)
        if op.kind != "Entry" { continue }
        const f = m.nodes.borrow(op.site)
        const sig = signature(ref m, op.site)?
        var name = "kd_{op.site}"
        if f.text == "main" { name = "main"; found = true }
        const id = clif.symbol(h, name, sig.clone(), 0)
        if id < 0 { return Err(clif.error()) }
        ids.set(op.site, id)
        imports = "{imports} sig{id} = {sig}\n fn{id} = u0:{id} sig{id}\n"
    }
    if !found { return Err("missing main") }
    for pc in 0..graph.len() {
        const op = graph.borrow(pc)
        if op.kind != "Entry" { continue }
        const source = lower(ref m, ref graph, pc, ref imports, ref ids)?
        if clif.define(h, ids.get(op.site), source) < 0 { return Err(clif.error()) }
    }
    return Ok(true)
}

pub declare emit(m:ref semantic.Module, graph:ref List<mir.Op>, path:string):Result<boolean,string> {
    const h = clif.create()
    if h < 0 { return Err(clif.error()) }
    match populate(ref m, ref graph, h) {
        case Err(e) { clif.release(h); return Err(e) }
        case Ok(_) {}
    }
    if clif.emit(h, path) < 0 { return Err(clif.error()) }
    return Ok(true)
}
