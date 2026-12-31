@bake(layout)
@bake(heap)
@bake(tags)
@bake(callable)
@bake(wide)
@bake("../semantic/container.b")
@bake("../semantic/ffi.b")
@bake(std.bytes)
@bake(text)
@bake("../backend/clif.b")
@bake("../semantic/semantic.b")
@bake("../mir/mir.b")

-- Source node numbers index a frame of eight-byte scalar slots. A separate
-- block for each reachable MIR vertex keeps joins independent of emission order.
struct Recursive {
    pub ty:string
    pub release:int
    pub copy:int
}
struct Body {
    pub recursive:List<Recursive>
    pub varcode:string
    pub chunks:List<string>
    pub lines:int
    pub serial:int
    pub slots:string
    pub next_slot:int
    pub nodes:List<int>
    pub globals:List<int>
}
impl Body {
    declare pub storage(ref mut self, words:int):int {
        const slot = self.next_slot
        self.next_slot += 1
        const size = words * 8
        self.slots = "{self.slots} ss{slot} = explicit_slot {size}\n"
        return self.value("stack_addr.i64 ss{slot}")
    }
    declare pub transfer(ref mut self, dst:int, src:int, words:int) {
        for j in 0..words {
            const offset = j * 8
            const v = self.value("load.i64 v{src}+{offset}")
            self.line(" store v{v}, v{dst}+{offset}")
        }
    }
    declare pub binary(ref mut self, inst:string, a:int, b:int):int {
        if inst == "uadd_overflow" || inst == "usub_overflow" || inst == "umul_overflow" || inst == "sadd_overflow" || inst == "smul_overflow" || inst == "ssub_overflow" {
            const v = self.serial
            const flag = v + 1
            self.serial += 2
            self.line(" v{v}, v{flag} = {inst} v{a}, v{b}")
            self.line(" trapnz v{flag}, int_ovf")
            return v
        }
        return self.value("{inst} v{a}, v{b}")
    }
    -- Slots retain a canonical sign- or zero-extended representation.
    declare pub resize(ref mut self, v:int, ty:string, checked:boolean):int {
        if ty == "char" {
            const high = self.value("icmp_imm ugt v{v}, 1114111")
            const offset = self.value("iadd_imm v{v}, -55296")
            const surrogate = self.value("icmp_imm ult v{offset}, 2048")
            const invalid = self.value("bor v{high}, v{surrogate}")
            self.line(" trapnz v{invalid}, int_ovf")
            return v
        }
        const width = bits(ref ty)
        if width == 64 { return v }
        const reduced = self.value("ireduce.i{width} v{v}")
        var extend = "sextend"
        if unsigned(ref ty) { extend = "uextend" }
        const full = self.value("{extend}.i64 v{reduced}")
        if !checked { return full }
        const changed = self.value("icmp ne v{v}, v{full}")
        self.line(" trapnz v{changed}, int_ovf")
        return full
    }
    -- Float slots hold IEEE bits. Only operations use floating registers.
    declare pub unpack(ref mut self, bits:int, ty:ref string):int {
        if ty == "number" { return self.value("bitcast.f64 v{bits}") }
        const small = self.value("ireduce.i32 v{bits}")
        return self.value("bitcast.f32 v{small}")
    }
    declare pub pack(ref mut self, v:int, ty:ref string):int {
        if ty == "number" { return self.value("bitcast.i64 v{v}") }
        const bits = self.value("bitcast.i32 v{v}")
        return self.value("uextend.i64 v{bits}")
    }
    declare pub math(ref mut self, inst:string, a:int, b:int, ty:ref string, compare:boolean):int {
        if inst == "ishl" || inst == "sshr" || inst == "ushr" {
            const width = bits(ref ty)
            const bad = self.value("icmp_imm uge v{b}, {width}")
            self.line(" trapnz v{bad}, int_ovf")
            const count = self.value("ireduce.i32 v{b}")
            const shifted = self.binary(inst, a, count)
            return self.resize(shifted, ty.clone(), false)
        }
        if inst == "srem" {
            const width = bits(ref ty)
            const shift = width - 1
            const one = self.value("iconst.i64 1")
            const mask = self.value("ishl_imm v{one}, {shift}")
            const min = self.value("ineg v{mask}")
            const low = self.value("icmp eq v{a}, v{min}")
            const neg = self.value("icmp_imm eq v{b}, -1")
            const bad = self.value("band v{low}, v{neg}")
            self.line(" trapnz v{bad}, int_ovf")
        }
        if !floating(ref ty) { return self.binary(inst, a, b) }
        const x = self.unpack(a, ref ty)
        const y = self.unpack(b, ref ty)
        const value = self.binary(inst, x, y)
        if compare { return value }
        return self.pack(value, ref ty)
    }
    declare pub convert(ref mut self, v:int, from:ref string, to:ref string):int {
        if from == to { return v }
        if floating(ref from) {
            const x = self.unpack(v, ref from)
            if to == "number" {
                const wide = self.value("fpromote.f64 v{x}")
                return self.pack(wide, ref to)
            }
            if to == "f32" {
                const abs = self.value("fabs v{x}")
                const max = self.value("f64const 0x1.fffffep127")
                const bad = self.value("fcmp gt v{abs}, v{max}")
                self.line(" trapnz v{bad}, int_ovf")
                const small = self.value("fdemote.f32 v{x}")
                return self.pack(small, ref to)
            }
            if unsigned(ref to) { return self.value("fcvt_to_uint.i64 v{x}") }
            return self.value("fcvt_to_sint.i64 v{x}")
        }
        if floating(ref to) {
            var width = "f64"
            if to == "f32" { width = "f32" }
            var op = "fcvt_from_sint"
            if unsigned(ref from) { op = "fcvt_from_uint" }
            const x = self.value("{op}.{width} v{v}")
            return self.pack(x, ref to)
        }
        if unsigned(ref from) != unsigned(ref to) {
            const invalid = self.value("icmp_imm slt v{v}, 0")
            self.line(" trapnz v{invalid}, int_ovf")
        }
        return v
    }
    declare pub line(ref mut self, text:string) {
        self.varcode = "{self.varcode}{text}\n"
        self.lines += 1
        if self.lines == 64 {
            self.chunks.push(self.varcode.clone())
            self.varcode = ""
            self.lines = 0
        }
    }
    declare pub finish(ref self):string {
        var prefix = ""
        for j in 0..self.chunks.len() {
            const chunk = self.chunks.borrow(j)
            prefix = "{prefix}{chunk}"
        }
        return "{prefix}{self.varcode}"
    }
    declare pub value(ref mut self, text:string):int {
        const id = self.serial
        self.serial += 1
        self.line(" v{id} = {text}")
        return id
    }
    -- A frame only needs storage for nodes used in this body. Module-wide
    -- indices can otherwise consume the host stack in a few recursive calls.
    declare pub constant(ref mut self, node:int):int {
        for j in 0..self.globals.len() {
            if self.globals.get(j) == node { return j + 4 }
        }
        self.globals.push(node)
        return self.globals.len() + 3
    }
    declare pub offset(ref mut self, node:int):int {
        for j in 0..self.nodes.len() {
            if self.nodes.get(j) == node { return j * 8 }
        }
        self.nodes.push(node)
        return (self.nodes.len() - 1) * 8
    }
    declare pub load(ref mut self, node:int):int {
        const offset = self.offset(node)
        return self.value("stack_load.i64 ss0+{offset}")
    }
    declare pub save(ref mut self, node:int, id:int) {
        const offset = self.offset(node)
        self.line(" stack_store v{id}, ss0+{offset}")
    }
}

declare bits(ty:ref string):int {
    if ty == "u8" || ty == "i8" { return 8 }
    if ty == "u16" || ty == "i16" { return 16 }
    if ty == "u32" || ty == "i32" { return 32 }
    return 64
}
declare unsigned(ty:ref string):boolean {
    return ty == "char" || ty == "u8" || ty == "u16" || ty == "u32" || ty == "u64" || ty == "usize"
}
declare integral(ty:ref string):boolean {
    return unsigned(ref ty) || ty == "int" || ty == "isize" || ty == "i8" || ty == "i16" || ty == "i32"
}
declare floating(ty:ref string):boolean {
    return ty == "number" || ty == "f32"
}
-- The lexer validated a single scalar or one escape.
declare codepoint(text:ref string):int {
    const raw = bytes.from_utf8(ref text)
    const first = raw.get(1) as int
    if first == 92 {
        const escaped = raw.get(2) as int
        if escaped == 110 { return 10 }
        if escaped == 114 { return 13 }
        if escaped == 116 { return 9 }
        if escaped == 48 { return 0 }
        return escaped
    }
    if first < 128 { return first }
    var scalar = first & 31
    if raw.len() == 5 { scalar = first & 15 }
    if raw.len() == 6 { scalar = first & 7 }
    for j in 2..raw.len() - 1 { scalar = scalar * 64 + ((raw.get(j) as int) & 63) }
    return scalar
}

declare scalar(ty:string):boolean {
    return integral(ref ty) || floating(ref ty) || ty == "boolean" || ty == "string" || ffi.pointer(ty.clone()) || container.family(ty.clone()) == "$borrow"
}
declare shape(m:ref semantic.Module, ty:string):Result<List<layout.Field>,string> {
    var leaves = List<layout.Field>.new()
    flatten(ref m, ty, ref mut leaves, 0)?
    return Ok(leaves)
}

declare flatten(m:ref semantic.Module, ty:string, leaves:ref mut List<layout.Field>, depth:int):Result<boolean,string> {
    if depth > 64 || leaves.len() >= 4096 { return Err("aggregate layout too large for {ty}") }
    if ty == "u128" || ty == "i128" {
        leaves.push(layout.Field { name:"lo"; ty:"u64" })
        leaves.push(layout.Field { name:"hi"; ty:"u64" })
        return Ok(true)
    }
    if scalar(ty.clone()) {
        leaves.push(layout.Field { name:""; ty:ty })
        return Ok(true)
    }
    if container.heap(ty.clone()) {
        const part = container.slot(ty.clone(), 1)
        if part.1 != "" { return Err("unsupported heap element {ty}") }
        leaves.push(layout.Field { name:"data"; ty:"usize" })
        leaves.push(layout.Field { name:"size"; ty:"usize" })
        leaves.push(layout.Field { name:"heap"; ty:ty })
        return Ok(true)
    }
    const family = container.family(ty.clone())
    if family == "fn" || family == "fnmut" || semantic.closure_type(ref ty) {
        leaves.push(layout.Field { name:"body"; ty:"int" })
        const targets = callable.targets(ref m, ty)
        for j in 0..targets.len() {
            const slots = callable.captures(ref m, targets.get(j))
            for k in 0..slots.len() {
                const id = slots.get(k)
                const slot = m.nodes.borrow(id)
                if slot.mode != "" { leaves.push(layout.Field { name:"loan"; ty:"usize" }) }
                else { flatten(ref m, m.types.get(id), ref mut leaves, depth + 1)? }
            }
        }
        return Ok(true)
    }
    const variants = tags.variants(ref m, ty.clone())
    if variants.len() > 0 {
        leaves.push(layout.Field { name:"tag"; ty:"int" })
        for j in 0..variants.len() {
            const variant = variants.borrow(j)
            for k in 0..variant.payload.len() {
                flatten(ref m, variant.payload.get(k), ref mut leaves, depth + 1)?
            }
        }
        return Ok(true)
    }
    const fields = layout.fields(ref m, ty.clone())
    if fields.len() == 0 && mir.destructor(ref m, ty.clone()) < 0 { return Err("unsupported layout {ty}") }
    for j in 0..fields.len() {
        const part = fields.borrow(j)
        flatten(ref m, part.ty.clone(), ref mut leaves, depth + 1)?
    }
    -- The trailing live word moves with the value. Reverse traversal calls
    -- the enclosing destructor before descending into its owned fields.
    if mir.destructor(ref m, ty.clone()) >= 0 {
        if leaves.len() >= 4096 { return Err("aggregate layout too large for {ty}") }
        leaves.push(layout.Field { name:"drop"; ty:ty })
    }
    return Ok(true)
}

declare payload_offset(m:ref semantic.Module, variants:ref List<tags.Variant>, tag:int):Result<int,string> {
    var offset = 8
    for j in 0..tag {
        const variant = variants.borrow(j)
        for k in 0..variant.payload.len() {
            const fields = shape(ref m, variant.payload.get(k))?
            offset += fields.len() * 8
        }
    }
    return Ok(offset)
}

declare displacement(m:ref semantic.Module, fields:ref List<layout.Field>, index:int):Result<int,string> {
    var offset = 0
    for j in 0..index {
        const field = fields.borrow(j)
        const leaves = shape(ref m, field.ty.clone())?
        offset += leaves.len() * 8
    }
    return Ok(offset)
}

declare abi(ty:string):Result<string,string> {
    if !ffi.scalar(ty.clone()) { return Err("unsupported C type {ty}") }
    if ty == "number" { return Ok("f64") }
    if ty == "f32" { return Ok("f32") }
    const width = bits(ref ty)
    return Ok("i{width}")
}

declare external(m:ref semantic.Module, site:int):Result<string,string> {
    const decl = m.nodes.borrow(site)
    var args = ""
    for j in 1..decl.children.len() {
        const id = decl.children.get(j)
        const part = m.nodes.borrow(id)
        if part.kind == "Number" { return Err("unsupported variadic call at {part.start}") }
        if part.kind != "Parameter" { continue }
        const ty = abi(m.types.get(id))?
        if args != "" { args = "{args}, " }
        args = "{args}{ty}"
    }
    if m.types.get(site) == "void" { return Ok("({args})") }
    const returned = abi(m.types.get(site))?
    return Ok("({args}) -> {returned}")
}

-- Convert C register values to internal slots and back at callback boundaries.
declare wrapper(m:ref semantic.Module, site:int, callee:int, imports:ref string):Result<string,string> {
    const sig = external(ref m, site)?
    const decl = m.nodes.borrow(site)
    var body = Body { varcode:""; serial:0; slots:""; next_slot:1; nodes:List<int>.new(); globals:List<int>.new(); chunks:List<string>.new(); lines:0; recursive:List<Recursive>.new() }
    var params = ""
    for j in 1..decl.children.len() {
        const arg = decl.children.get(j)
        const node = m.nodes.borrow(arg)
        if node.kind != "Parameter" { continue }
        const repr = abi(m.types.get(arg))?
        if params != "" { params = "{params}, " }
        params = "{params}v{body.serial}: {repr}"
        body.serial += 1
    }
    if params != "" { params = "({params})" }
    body.line("block0{params}:")
    var args = ""
    var index = 0
    for j in 1..decl.children.len() {
        const arg = decl.children.get(j)
        const node = m.nodes.borrow(arg)
        if node.kind != "Parameter" { continue }
        const ty = m.types.get(arg)
        var v = index
        if floating(ref ty) { v = body.pack(v, ref ty) }
        else { if bits(ref ty) < 64 {
            var extend = "sextend"
            if unsigned(ref ty) { extend = "uextend" }
            v = body.value("{extend}.i64 v{v}")
        } }
        if args != "" { args = "{args}, " }
        args = "{args}v{v}"
        index += 1
    }
    const output = m.types.get(site)
    if output == "void" {
        body.line(" call fn{callee}({args})")
        body.line(" return")
    } else {
        var v = body.value("call fn{callee}({args})")
        const width = bits(ref output)
        if floating(ref output) { v = body.unpack(v, ref output) }
        else { if width < 64 { v = body.value("ireduce.i{width} v{v}") } }
        body.line(" return v{v}")
    }
    return Ok("function %callback{sig} {{{imports}{body.finish()}}}")
}

declare runtime_import(name:string, sig:string):int {
    if name == "putchar" && sig == "(i32) -> i32" { return 0 }
    if name == "strdup" && sig == "(i64) -> i64" { return 3 }
    if name == "free" && sig == "(i64)" { return 4 }
    if name == "puts" && sig == "(i64) -> i32" { return 5 }
    if name == "strcmp" && sig == "(i64, i64) -> i32" { return 6 }
    if name == "strtod" && sig == "(i64, i64) -> f64" { return 7 }
    if name == "strtof" && sig == "(i64, i64) -> f32" { return 8 }
    if name == "write" && sig == "(i32, i64, i64) -> i64" { return 10 }
    if name == "abort" && sig == "()" { return 11 }
    if name == "realloc" && sig == "(i64, i64) -> i64" { return 16 }
    if name == "malloc" && sig == "(i64) -> i64" { return 13 }
    if name == "memcpy" && sig == "(i64, i64, i64) -> i64" { return 14 }
    if name == "strlen" && sig == "(i64) -> i64" { return 12 }
    return -1
}

declare environment_offset(m:ref semantic.Module, ty:string, target:int):Result<int,string> {
    const targets = callable.targets(ref m, ty.clone())
    var offset = 8
    for j in 0..targets.len() {
        if targets.get(j) == target { return Ok(offset) }
        const slots = callable.captures(ref m, targets.get(j))
        for k in 0..slots.len() {
            const id = slots.get(k)
            const slot = m.nodes.borrow(id)
            if slot.mode != "" { offset += 8 }
            else {
                const fields = shape(ref m, m.types.get(id))?
                offset += fields.len() * 8
            }
        }
    }
    return Err("unknown callable body {target} for {ty}")
}

declare signature(m:ref semantic.Module, site:int):Result<string,string> {
    const f = m.nodes.borrow(site)
    if f.kind != "Closure" && f.kind != "Function" && f.kind != "Method" { return Err("unsupported native body {f.kind} at {f.start}") }
    var args = ""
    if f.kind == "Closure" { args = "i64" }
    for j in 0..f.children.len() {
        const id = f.children.get(j)
        const arg = m.nodes.borrow(id)
        if arg.kind != "Parameter" { continue }
        if !scalar(m.types.get(id)) { shape(ref m, m.types.get(id))? }
        if args != "" { args = "{args}, " }
        args = "{args}i64"
    }
    const ty = callable.output(ref m, site)
    if f.text == "main" || f.text == "M0$main" {
        if args != "" || ty != "void" { return Err("expected main() returning void") }
        return Ok("() -> i32")
    }
    if ty == "void" { return Ok("({args})") }
    if m.modes.get(site) != "" || (f.kind == "Closure" && f.mode != "") { return Ok("({args}) -> i64") }
    if !scalar(ty.clone()) {
        shape(ref m, ty.clone())?
        if args == "" { return Ok("(i64)") }
        return Ok("(i64, {args})")
    }
    return Ok("({args}) -> i64")
}

declare instruction(kind:string, ty:string):string {
    if floating(ref ty) {
        if kind == "Binary.Plus" || kind == "AddAssign" { return "fadd" }
        if kind == "Binary.Minus" || kind == "SubAssign" { return "fsub" }
        if kind == "Binary.Star" || kind == "MulAssign" { return "fmul" }
        if kind == "Binary.Slash" || kind == "DivAssign" { return "fdiv" }
        if kind == "Binary.Equal" { return "fcmp eq" }
        if kind == "Binary.NotEqual" { return "fcmp ne" }
        if kind == "Binary.Less" { return "fcmp lt" }
        if kind == "Binary.Greater" { return "fcmp gt" }
        if kind == "Binary.Le" { return "fcmp le" }
        if kind == "Binary.Ge" { return "fcmp ge" }
        return ""
    }
    if kind == "Binary.Amp" { return "band" }
    if kind == "Binary.Pipe" { return "bor" }
    if kind == "Binary.Caret" { return "bxor" }
    if kind == "Binary.Shl" { return "ishl" }
    if kind == "Binary.Shr" {
        if unsigned(ref ty) || ty == "u128" { return "ushr" }
        return "sshr"
    }
    if unsigned(ref ty) || ty == "u128" {
        if kind == "Binary.Plus" || kind == "AddAssign" { return "uadd_overflow" }
        if kind == "Binary.Minus" || kind == "SubAssign" { return "usub_overflow" }
        if kind == "Binary.Star" || kind == "MulAssign" { return "umul_overflow" }
        if kind == "Binary.Slash" || kind == "DivAssign" { return "udiv" }
        if kind == "Binary.Percent" { return "urem" }
        if kind == "Binary.Less" { return "icmp ult" }
        if kind == "Binary.Greater" { return "icmp ugt" }
        if kind == "Binary.Le" { return "icmp ule" }
        if kind == "Binary.Ge" { return "icmp uge" }
    }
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

declare wide_math(body:ref mut Body, inst:string, left:int, right:int, comparison:boolean):Result<int,string> {
    const dst = body.storage(2)
    if inst == "umul_overflow" {
        body.line(" call fn20(v{left}, v{right}, v{dst})")
        return Ok(dst)
    }
    if inst == "" || inst == "smul_overflow" || inst == "sdiv" || inst == "udiv" || inst == "srem" || inst == "urem" {
        return Err("unsupported wide operation {inst}")
    }
    const a = body.value("load.i128 v{left}")
    var b = body.value("load.i128 v{right}")
    if inst == "ishl" || inst == "ushr" || inst == "sshr" {
        const limit = body.value("iconst.i64 128")
        const bound = body.value("uextend.i128 v{limit}")
        const invalid = body.value("icmp uge v{b}, v{bound}")
        body.line(" trapnz v{invalid}, int_ovf")
        b = body.value("ireduce.i32 v{b}")
    }
    const v = body.binary(inst, a, b)
    if comparison { return Ok(body.value("uextend.i64 v{v}")) }
    body.line(" store v{v}, v{dst}")
    return Ok(dst)
}

declare operand(m:ref semantic.Module, i:int):int {
    const node = m.nodes.borrow(i)
    if node.kind == "Unary.Move" || node.kind == "Unary.Ref" || node.kind == "Unary.Mut" { return node.children.get(0) }
    return i
}

declare clear_elements(m:ref semantic.Module, body:ref mut Body, ids:ref List<int>, fresh:ref mut int, descriptor:int, ty:string, depth:int):Result<boolean,string> {
    if scalar(ty.clone()) {
        var flag = 0
        if ty == "string" { flag = 1 }
        const strings = body.value("iconst.i64 {flag}")
        body.line(" call fn19(v{descriptor}, v{strings})")
        return Ok(true)
    }
    const fields = shape(ref m, ty.clone())?
    const width = fields.len() * 8
    const header = fresh
    const visit = fresh + 1
    const done = fresh + 2
    fresh += 3
    body.line(" jump block{header}")
    body.line("block{header}:")
    const len = body.value("load.i64 v{descriptor}+8")
    body.line(" brif v{len}, block{visit}, block{done}")
    body.line("block{visit}:")
    const last = body.value("iadd_imm v{len}, -1")
    body.line(" store v{last}, v{descriptor}+8")
    const data = body.value("load.i64 v{descriptor}")
    const delta = body.value("imul_imm v{last}, {width}")
    const ptr = body.value("iadd v{data}, v{delta}")
    release_value(ref m, ref mut body, ref ids, ref mut fresh, ptr, ty, depth)?
    body.line(" jump block{header}")
    body.line("block{done}:")
    return Ok(true)
}

declare release_value(m:ref semantic.Module, body:ref mut Body, ids:ref List<int>, fresh:ref mut int, ptr:int, target:string, depth:int):Result<boolean,string> {
    if depth > 0 {
        for i in 0..body.recursive.len() {
            const helper = body.recursive.get(i)
            if helper.ty == target {
                body.line(" call fn{helper.release}(v{ptr})")
                return Ok(true)
            }
        }
    }
    if depth > 32 { return Err("unsupported recursive heap cleanup {target}") }
    const fields = shape(ref m, target)?
    const zero = body.value("iconst.i64 0")
    var j = fields.len()
    while j > 0 {
        j -= 1
        const field = fields.borrow(j)
        const offset = j * 8
        if field.name == "heap" {
            const start_offset = offset - 16
            const descriptor = body.value("iadd_imm v{ptr}, {start_offset}")
            const part = container.slot(field.ty.clone(), 1)
            clear_elements(ref m, ref mut body, ref ids, ref mut fresh, descriptor, part.0, depth + 1)?
            const data = body.value("load.i64 v{descriptor}")
            body.line(" call fn4(v{data})")
            body.line(" store v{zero}, v{descriptor}")
            body.line(" store v{zero}, v{descriptor}+16")
            continue
        }
        if field.name == "drop" {
            const method = mir.destructor(ref m, field.ty.clone())
            const callee = ids.get(method)
            if callee < 0 { return Err("missing destructor for {field.ty}") }
            const parts = shape(ref m, field.ty.clone())?
            const base = (j + 1 - parts.len()) * 8
            const live = body.value("load.i64 v{ptr}+{offset}")
            const invoke = fresh
            const resume = fresh + 1
            fresh += 2
            body.line(" brif v{live}, block{invoke}, block{resume}")
            body.line("block{invoke}:")
            body.line(" store v{zero}, v{ptr}+{offset}")
            const receiver = body.value("iadd_imm v{ptr}, {base}")
            body.line(" call fn{callee}(v{receiver})")
            body.line(" jump block{resume}")
            body.line("block{resume}:")
            continue
        }
        if field.ty != "string" { continue }
        const old = body.value("load.i64 v{ptr}+{offset}")
        body.line(" call fn4(v{old})")
        body.line(" store v{zero}, v{ptr}+{offset}")
    }
    return Ok(true)
}

declare append_element(m:ref semantic.Module, body:ref mut Body, descriptor:int, value:int, ty:string):Result<boolean,string> {
    const parts = shape(ref m, ty.clone())?
    const width = parts.len() * 8
    const stride = body.value("iconst.i64 {width}")
    const dst = body.value("call fn17(v{descriptor}, v{stride})")
    if scalar(ty.clone()) { body.line(" store v{value}, v{dst}") }
    else { body.transfer(dst, value, parts.len()) }
    return Ok(true)
}

declare copy_value(m:ref semantic.Module, body:ref mut Body, src:int, ty:string, fresh:ref mut int, depth:int):Result<int,string> {
    if depth > 32 { return Err("unsupported recursive clone {ty}") }
    if ty == "string" {
        const copy = body.value("call fn3(v{src})")
        body.line(" trapz v{copy}, user1")
        return Ok(copy)
    }
    if scalar(ty.clone()) { return Ok(src) }
    const fields = shape(ref m, ty.clone())?
    const dst = body.storage(fields.len())
    if depth > 0 {
        for i in 0..body.recursive.len() {
            const helper = body.recursive.get(i)
            if helper.ty == ty {
                body.line(" call fn{helper.copy}(v{src}, v{dst})")
                return Ok(dst)
            }
        }
    }
    body.transfer(dst, src, fields.len())
    for j in 0..fields.len() {
        const field = fields.borrow(j)
        if field.name == "drop" { return Err("cannot clone destructor owner {ty}") }
        if field.name == "heap" {
            const base = (j - 2) * 8
            const source = body.value("iadd_imm v{src}, {base}")
            const descriptor = body.value("iadd_imm v{dst}, {base}")
            const part = container.slot(field.ty.clone(), 1)
            const parts = shape(ref m, part.0.clone())?
            const width = parts.len() * 8
            const stride = body.value("iconst.i64 {width}")
            const zero = body.value("iconst.i64 0")
            body.line(" store v{zero}, v{descriptor}")
            body.line(" store v{zero}, v{descriptor}+8")
            body.line(" store v{zero}, v{descriptor}+16")
            const len = body.value("load.i64 v{source}+8")
            const header = fresh
            const visit = fresh + 1
            const done = fresh + 2
            fresh += 3
            body.line(" jump block{header}")
            body.line("block{header}:")
            const pos = body.value("load.i64 v{descriptor}+8")
            const more = body.value("icmp ult v{pos}, v{len}")
            body.line(" brif v{more}, block{visit}, block{done}")
            body.line("block{visit}:")
            var element = body.value("call fn18(v{source}, v{pos}, v{stride})")
            if scalar(part.0.clone()) { element = body.value("load.i64 v{element}") }
            const copy = copy_value(ref m, ref mut body, element, part.0.clone(), ref mut fresh, depth + 1)?
            append_element(ref m, ref mut body, descriptor, copy, part.0.clone())?
            body.line(" jump block{header}")
            body.line("block{done}:")
            continue
        }
        if field.ty != "string" { continue }
        const offset = j * 8
        const value = body.value("load.i64 v{src}+{offset}")
        const duplicate = fresh
        const done = fresh + 1
        fresh += 2
        body.line(" brif v{value}, block{duplicate}, block{done}")
        body.line("block{duplicate}:")
        const copy = body.value("call fn3(v{value})")
        body.line(" trapz v{copy}, user1")
        body.line(" store v{copy}, v{dst}+{offset}")
        body.line(" jump block{done}")
        body.line("block{done}:")
    }
    return Ok(dst)
}

declare lower(m:ref semantic.Module, graph:ref List<mir.Op>, entry:int, imports:ref string, ids:ref List<int>, data_ids:ref List<int>, recursive:ref List<Recursive>):Result<string,string> {
    const start = graph.borrow(entry)
    const f = m.nodes.borrow(start.site)
    const sig = signature(ref m, start.site)?
    var body = Body { varcode:""; serial:0; slots:""; next_slot:1; nodes:List<int>.new(); globals:List<int>.new(); chunks:List<string>.new(); lines:0; recursive:List<Recursive>.new() }
    body.recursive = recursive.clone()
    const output = callable.output(ref m, start.site)
    const aggregate = output != "void" && !scalar(output.clone()) && m.modes.get(start.site) == "" && (f.kind != "Closure" || f.mode == "")
    var params = ""
    if aggregate { params = "v0: i64"; body.serial = 1 }
    if f.kind == "Closure" {
        if params != "" { params = "{params}, " }
        params = "{params}v{body.serial}: i64"
        body.serial += 1
    }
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
    if aggregate { index = 1 }
    if f.kind == "Closure" {
        const slots = callable.captures(ref m, start.site)
        var offset = 0
        for j in 0..slots.len() {
            const id = slots.get(j)
            const slot = m.nodes.borrow(id)
            var ptr = body.value("iadd_imm v{index}, {offset}")
            if slot.mode != "" { ptr = body.value("load.i64 v{ptr}"); offset += 8 }
            else {
                const parts = shape(ref m, m.types.get(id))?
                offset += parts.len() * 8
            }
            body.save(id, ptr)
        }
        index += 1
    }
    for j in 0..f.children.len() {
        const id = f.children.get(j)
        const arg = m.nodes.borrow(id)
        if arg.kind == "Parameter" {
            if m.modes.get(id) == "" && !scalar(m.types.get(id)) {
                const fields = shape(ref m, m.types.get(id))?
                const dst = body.storage(fields.len())
                body.transfer(dst, index, fields.len())
                body.save(id, dst)
            } else { body.save(id, index) }
            index += 1
        }
    }
    -- Each possible owner starts empty, including declarations after early returns.
    var before = entry
    while before > 0 {
        before -= 1
        const local = graph.borrow(before)
        if local.kind == "Entry" { break }
        if (local.kind == "Init" || local.kind == "Reserve") && !scalar(m.types.get(local.root)) {
            const fields = shape(ref m, m.types.get(local.root))?
            const dst = body.storage(fields.len())
            const zero = body.value("iconst.i64 0")
            for j in 0..fields.len() {
                const offset = j * 8
                body.line(" store v{zero}, v{dst}+{offset}")
            }
            body.save(local.root, dst)
        }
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
    var fresh = graph.len()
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
        if k == "Case" {
            const context = tags.context(ref m, i)
            if context.0 < 0 { return Err("missing match subject at {n.start}") }
            const subject = m.types.get(context.0)
            const variants = tags.variants(ref m, subject.clone())
            const ptr = body.load(context.0)
            const tag = tags.index(ref variants, n.text.clone())
            if tag < 0 && n.text != "_" { return Err("unknown variant {n.text}") }
            if tag >= 0 {
                const actual = body.value("load.i64 v{ptr}")
                const selected = body.value("icmp_imm eq v{actual}, {tag}")
                if op.other >= 0 {
                    pending.push(op.other)
                    body.line(" brif v{selected}, block{fresh}, block{op.other}")
                    body.line("block{fresh}:")
                    fresh += 1
                } else { body.line(" trapz v{selected}, user4") }
                const arm = m.nodes.borrow(context.1)
                var first = 1
                if arm.children.get(0) != i { first = 2 }
                var offset = payload_offset(ref m, ref variants, tag)?
                const variant = variants.borrow(tag)
                for j in 0..variant.payload.len() {
                    const id = arm.children.get(first + j)
                    const input = variant.payload.get(j)
                    const fields = shape(ref m, input.clone())?
                    if m.targets.get(id) == id {
                        const src = body.value("iadd_imm v{ptr}, {offset}")
                        if m.modes.get(id) != "" { body.save(id, src) }
                        else {
                            if scalar(input.clone()) {
                                const value = body.value("load.i64 v{src}")
                                body.save(id, value)
                            } else {
                                const dst = body.load(id)
                                body.transfer(dst, src, fields.len())
                            }
                            const zero = body.value("iconst.i64 0")
                            for word in 0..fields.len() {
                                const delta = word * 8
                                body.line(" store v{zero}, v{src}+{delta}")
                            }
                        }
                    }
                    offset += fields.len() * 8
                }
            }
            pending.push(op.next)
            body.line(" jump block{op.next}")
            continue
        }
        if k == "Init" && n.kind == "Id" {
            pending.push(op.next)
            body.line(" jump block{op.next}")
            continue
        }
        if k == "Unwrap" {
            const src = body.load(n.children.get(0))
            const tag = body.value("load.i64 v{src}")
            const payload = body.value("iadd_imm v{src}, 8")
            var value = payload
            if scalar(ty.clone()) { value = body.value("load.i64 v{payload}") }
            body.save(i, value)
            pending.push(op.next)
            pending.push(op.other)
            body.line(" brif v{tag}, block{op.other}, block{op.next}")
            continue
        }
        if k == "Return" && n.kind == "Try" {
            const source = n.children.get(0)
            const src = body.load(source)
            const from = tags.variants(ref m, m.types.get(source))
            const to = tags.variants(ref m, output.clone())
            if from.len() != 2 || to.len() != 2 { return Err("unsupported propagation at {n.start}") }
            const fields = shape(ref m, output.clone())?
            const zero = body.value("iconst.i64 0")
            for word in 1..fields.len() {
                const delta = word * 8
                body.line(" store v{zero}, v0+{delta}")
            }
            const tag = body.value("iconst.i64 1")
            body.line(" store v{tag}, v0")
            const failure = to.borrow(1)
            if failure.payload.len() > 0 {
                const input_offset = payload_offset(ref m, ref from, 1)?
                const output_offset = payload_offset(ref m, ref to, 1)?
                const a = body.value("iadd_imm v{src}, {input_offset}")
                const b = body.value("iadd_imm v0, {output_offset}")
                const parts = shape(ref m, failure.payload.get(0))?
                body.transfer(b, a, parts.len())
            }
            body.line(" return")
            continue
        }
        if k == "Return" {
            if f.text == "main" || f.text == "M0$main" {
                const zero = body.value("iconst.i32 0")
                body.line(" return v{zero}")
                continue
            }
            if output == "void" { body.line(" return"); continue }
            var source = -1
            if n.kind == "Return" && n.children.len() == 1 { source = n.children.get(0) }
            if n.kind == "Closure" { source = n.children.get(n.children.len() - 1) }
            if source < 0 { return Err("missing return value at {n.start}") }
            const v = body.load(operand(ref m, source))
            if aggregate {
                const fields = shape(ref m, output.clone())?
                body.transfer(0, v, fields.len())
                body.line(" return")
            } else { body.line(" return v{v}") }
            continue
        }
        if k == "Call" && op.next < 0 {
            const head = m.nodes.borrow(n.children.get(0))
            if head.text != "panic" || n.children.len() != 2 { return Err("unsupported terminal call at {n.start}") }
            const message = body.load(n.children.get(1))
            const len = body.value("call fn12(v{message})")
            const fd = body.value("iconst.i32 2")
            body.value("call fn10(v{fd}, v{message}, v{len})")
            const newline = body.value("global_value.i64 gv3")
            const one = body.value("iconst.i64 1")
            body.value("call fn10(v{fd}, v{newline}, v{one})")
            body.line(" call fn11()")
            body.line(" trap user3")
            continue
        }
        if op.next < 0 { return Err("unsupported terminal {k} at {n.start}") }
        pending.push(op.next)
        if k == "Callback" {
            const id = ids.get(i)
            if id < 0 { return Err("missing callback at {n.start}") }
            const address = body.value("func_addr.i64 fn{id}")
            body.save(i, address)
            body.line(" jump block{op.next}")
            continue
        }
        if k == "CString" || k == "RawCast" || k == "Offset" || k == "RawLoad" || k == "RawStore" || k == "ForeignCall" {
            var returned = -1
            if k == "CString" {
                const global_id = body.constant(n.children.get(0))
                returned = body.value("global_value.i64 gv{global_id}")
            }
            if k == "RawCast" { returned = body.load(n.children.get(0)) }
            if k == "Offset" {
                const ptr = body.load(n.children.get(1))
                const subscript = body.load(n.children.get(2))
                const element = ffi.element(ty.clone())
                var stride = bits(ref element) / 8
                if element == "f32" { stride = 4 }
                const offset = body.value("imul_imm v{subscript}, {stride}")
                returned = body.value("iadd v{ptr}, v{offset}")
            }
            if k == "RawLoad" {
                const ptr = body.load(n.children.get(0))
                const repr = abi(ty.clone())?
                returned = body.value("load.{repr} v{ptr}")
            }
            if k == "RawStore" {
                const lhs = m.nodes.borrow(n.children.get(0))
                const ptr = body.load(lhs.children.get(0))
                const arg = n.children.get(1)
                const input = m.types.get(arg)
                const width = bits(ref input)
                var value = body.load(arg)
                if floating(ref input) { value = body.unpack(value, ref input) }
                else { if width < 64 { value = body.value("ireduce.i{width} v{value}") } }
                body.line(" store v{value}, v{ptr}")
            }
            if k == "ForeignCall" {
                const id = ids.get(m.targets.get(i))
                if id < 0 { return Err("unknown import at {n.start}") }
                var args = ""
                for j in 1..n.children.len() {
                    const arg = n.children.get(j)
                    const input = m.types.get(arg)
                    const width = bits(ref input)
                    var value = body.load(arg)
                    if floating(ref input) { value = body.unpack(value, ref input) }
                    else { if width < 64 { value = body.value("ireduce.i{width} v{value}") } }
                    if args != "" { args = "{args}, " }
                    args = "{args}v{value}"
                }
                if ty == "void" { body.line(" call fn{id}({args})") }
                else { returned = body.value("call fn{id}({args})") }
            }
            if returned >= 0 {
                if floating(ref ty) { returned = body.pack(returned, ref ty) }
                else { if bits(ref ty) < 64 {
                    var extend = "sextend"
                    if unsigned(ref ty) { extend = "uextend" }
                    returned = body.value("{extend}.i64 v{returned}")
                } }
                body.save(i, returned)
            }
            body.line(" jump block{op.next}")
            continue
        }
        if k == "CopyElement" {
            const src = body.load(i)
            const copy = copy_value(ref m, ref mut body, src, ty.clone(), ref mut fresh, 0)?
            body.save(i, copy)
            body.line(" jump block{op.next}")
            continue
        }
        if k == "Unit" || k == "Call" {
            var name = ""
            const target = m.targets.get(i)
            if target >= 0 {
                const decl = m.nodes.borrow(target)
                if decl.kind == "Variant" { name = decl.text.clone() }
            } else {
                if k == "Unit" { name = "None" }
                else {
                    const head = m.nodes.borrow(n.children.get(0))
                    if head.text == "Some" || head.text == "Ok" || head.text == "Err" { name = head.text.clone() }
                }
            }
            if name != "" {
                const variants = tags.variants(ref m, ty.clone())
                const tag = tags.index(ref variants, name.clone())
                if tag < 0 { return Err("unknown constructor {name}") }
                const fields = shape(ref m, ty.clone())?
                const ptr = body.storage(fields.len())
                const zero = body.value("iconst.i64 0")
                for word in 1..fields.len() {
                    const delta = word * 8
                    body.line(" store v{zero}, v{ptr}+{delta}")
                }
                const discriminant = body.value("iconst.i64 {tag}")
                body.line(" store v{discriminant}, v{ptr}")
                var offset = payload_offset(ref m, ref variants, tag)?
                const variant = variants.borrow(tag)
                for j in 0..variant.payload.len() {
                    const input = variant.payload.get(j)
                    const value = body.load(operand(ref m, n.children.get(j + 1)))
                    if scalar(input.clone()) {
                        body.line(" store v{value}, v{ptr}+{offset}")
                        offset += 8
                    } else {
                        const parts = shape(ref m, input)?
                        const dst = body.value("iadd_imm v{ptr}, {offset}")
                        body.transfer(dst, value, parts.len())
                        offset += parts.len() * 8
                    }
                }
                body.save(i, ptr)
                body.line(" jump block{op.next}")
                continue
            }
        }
        if k == "FunctionValue" || k == "Closure" {
            var target = i
            if k == "FunctionValue" { target = m.targets.get(i) }
            var representation = ty.clone()
            if k == "Closure" {
                const next = graph.borrow(op.next)
                if next.kind == "Init" { representation = m.types.get(next.root) }
            }
            const fields = shape(ref m, representation.clone())?
            const dst = body.storage(fields.len())
            const tag = body.value("iconst.i64 {target}")
            body.line(" store v{tag}, v{dst}")
            const zero = body.value("iconst.i64 0")
            for word in 1..fields.len() {
                const delta = word * 8
                body.line(" store v{zero}, v{dst}+{delta}")
            }
            const slots = callable.captures(ref m, target)
            var offset = environment_offset(ref m, representation.clone(), target)?
            for j in 0..slots.len() {
                const id = slots.get(j)
                const slot = m.nodes.borrow(id)
                const value = body.load(id)
                if slot.mode != "" || scalar(m.types.get(id)) {
                    body.line(" store v{value}, v{dst}+{offset}")
                    offset += 8
                } else {
                    const parts = shape(ref m, m.types.get(id))?
                    const ptr = body.value("iadd_imm v{dst}, {offset}")
                    body.transfer(ptr, value, parts.len())
                    offset += parts.len() * 8
                }
            }
            body.save(i, dst)
            body.line(" jump block{op.next}")
            continue
        }
        if k == "Dispatch" {
            const receiver = n.children.get(0)
            const ptr = body.load(receiver)
            const tag = body.value("load.i64 v{ptr}")
            const signature_key = m.types.get(receiver)
            const targets = callable.targets(ref m, signature_key.clone())
            if targets.len() == 0 { return Err("unresolved callable {signature_key}") }
            var out = -1
            if ty != "void" && !scalar(ty.clone()) && m.modes.get(i) == "" {
                const fields = shape(ref m, ty.clone())?
                out = body.storage(fields.len())
            }
            for j in 0..targets.len() {
                const target = targets.get(j)
                const callee = ids.get(target)
                if callee < 0 { return Err("missing callable body {target}") }
                const function = m.nodes.borrow(target)
                const selected = body.value("icmp_imm eq v{tag}, {target}")
                const invoke = fresh
                const other = fresh + 1
                fresh += 2
                body.line(" brif v{selected}, block{invoke}, block{other}")
                body.line("block{invoke}:")
                var args = ""
                if out >= 0 { args = "v{out}" }
                if function.kind == "Closure" {
                    const offset = environment_offset(ref m, signature_key.clone(), target)?
                    const env = body.value("iadd_imm v{ptr}, {offset}")
                    if args != "" { args = "{args}, " }
                    args = "{args}v{env}"
                }
                for pos in 1..n.children.len() {
                    const value = body.load(operand(ref m, n.children.get(pos)))
                    if args != "" { args = "{args}, " }
                    args = "{args}v{value}"
                }
                if ty == "void" || out >= 0 {
                    body.line(" call fn{callee}({args})")
                    if out >= 0 { body.save(i, out) }
                } else {
                    const value = body.value("call fn{callee}({args})")
                    body.save(i, value)
                }
                body.line(" jump block{op.next}")
                body.line("block{other}:")
            }
            body.line(" trap user5")
            continue
        }
        if k == "Candidate" {
            const candidate = body.load(operand(ref m, i))
            body.save(start.site, candidate)
            body.line(" jump block{op.next}")
            continue
        }
        if k == "RangeInit" || k == "RangeStep" {
            const id = n.children.get(0)
            var v = -1
            if k == "RangeInit" { v = body.load(n.children.get(1)) }
            else {
                const prev = body.load(id)
                if op.other >= 0 {
                    const limit = body.load(n.children.get(2))
                    const last = body.value("icmp eq v{prev}, v{limit}")
                    pending.push(op.other)
                    const next = body.value("iadd_imm v{prev}, 1")
                    body.save(id, next)
                    body.line(" brif v{last}, block{op.other}, block{op.next}")
                    continue
                }
                v = body.value("iadd_imm v{prev}, 1")
            }
            body.save(id, v)
            body.line(" jump block{op.next}")
            continue
        }
        if k == "Branch" || k == "Contract" {
            if k == "Contract" {
                const condition = body.load(i)
                pending.push(op.other)
                body.line(" brif v{condition}, block{op.next}, block{op.other}")
                continue
            }
            if n.kind == "For" {
                const current = body.load(n.children.get(0))
                const end = body.load(n.children.get(2))
                var predicate = "slt"
                if n.mode == "inclusive" { predicate = "sle" }
                const cond = body.value("icmp {predicate} v{current}, v{end}")
                pending.push(op.other)
                body.line(" brif v{cond}, block{op.next}, block{op.other}")
                continue
            }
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
        if k == "Eval" && (n.kind == "Str" || n.kind == "Type") { body.line(" jump block{op.next}"); continue }
        var address = -1
        if op.path.len() > 0 {
            address = body.load(op.root)
            var depth = op.path.len()
            var chain = List<int>.new()
            var node = i
            if n.kind == "Index" && container.family(m.types.get(n.children.get(0))) == "List" { node = n.children.get(0) }
            for j in 0..depth {
                const projection = m.nodes.borrow(node)
                if projection.kind != "Index" && projection.kind != "Field" { return Err("unsupported projection at {n.start}") }
                chain.push(node)
                node = projection.children.get(0)
            }
            var parent = m.types.get(op.root)
            while depth > 0 {
                depth -= 1
                const projection = m.nodes.borrow(chain.get(depth))
                const fields = layout.fields(ref m, parent.clone())
                const length = fields.len()
                if length == 0 { return Err("unsupported projection on {parent}") }
                var pos = 0
                if projection.kind == "Index" {
                    const idx = body.load(projection.children.get(1))
                    const bad = body.value("icmp_imm uge v{idx}, {length}")
                    const fail = fresh
                    const resume = fresh + 1
                    fresh += 2
                    body.line(" brif v{bad}, block{fail}, block{resume}")
                    body.line("block{fail}:")
                    const fd = body.value("iconst.i32 2")
                    const message = body.value("global_value.i64 gv2")
                    const length_bytes = body.value("iconst.i64 26")
                    body.value("call fn10(v{fd}, v{message}, v{length_bytes})")
                    body.line(" call fn11()")
                    body.line(" trap user2")
                    body.line("block{resume}:")
                    const stride = displacement(ref m, ref fields, 1)?
                    const offset = body.value("imul_imm v{idx}, {stride}")
                    address = body.value("iadd v{address}, v{offset}")
                } else {
                    pos = layout.index(ref fields, op.path.get(depth))
                    if pos < 0 { return Err("unknown field at {n.start}") }
                    const offset = displacement(ref m, ref fields, pos)?
                    address = body.value("iadd_imm v{address}, {offset}")
                }
                const selected = fields.borrow(pos)
                parent = selected.ty.clone()
                if container.family(parent.clone()) == "$borrow" {
                    address = body.value("load.i64 v{address}")
                    const inner = container.slot(parent.clone(), 1)
                    parent = inner.0
                }
            }
        }
        if n.kind == "Index" && container.family(m.types.get(n.children.get(0))) == "List" {
            var descriptor = address
            if descriptor < 0 { descriptor = body.load(op.root) }
            const subscript = body.load(n.children.get(1))
            const parts = shape(ref m, ty.clone())?
            const width = parts.len() * 8
            const stride = body.value("iconst.i64 {width}")
            address = body.value("call fn18(v{descriptor}, v{subscript}, v{stride})")
        }
        var constructing = k == "Eval" && n.kind == "Array"
        if k == "Call" && m.targets.get(i) < 0 {
            const head = m.nodes.borrow(n.children.get(0))
            if head.kind == "Field" {
                const member = m.nodes.borrow(head.children.get(1))
                if member.text == "clone" {
                    const src = body.load(head.children.get(0))
                    const copy = copy_value(ref m, ref mut body, src, ty.clone(), ref mut fresh, 0)?
                    body.save(i, copy)
                    body.line(" jump block{op.next}")
                    continue
                }
                constructing = member.text == "new"
            }
        }
        if constructing && container.heap(ty.clone()) {
            var first = 0
            if k == "Call" { first = 1 }
            shape(ref m, ty.clone())?
            const descriptor = body.storage(3)
            const zero = body.value("iconst.i64 0")
            body.line(" store v{zero}, v{descriptor}")
            body.line(" store v{zero}, v{descriptor}+8")
            body.line(" store v{zero}, v{descriptor}+16")
            for j in first..n.children.len() {
                const value = body.load(operand(ref m, n.children.get(j)))
                append_element(ref m, ref mut body, descriptor, value, m.types.get(n.children.get(j)))?
            }
            body.save(i, descriptor)
            body.line(" jump block{op.next}")
            continue
        }
        if k == "Eval" && (n.kind == "Record" || n.kind == "Array" || n.kind == "Tuple") {
            const fields = shape(ref m, ty.clone())?
            const ptr = body.storage(fields.len())
            const members = layout.fields(ref m, ty.clone())
            var pos = 0
            if n.kind == "Record" { pos = 1 }
            var count = 0
            while pos < n.children.len() {
                var dest = pos
                if n.kind == "Record" {
                    const label = m.nodes.borrow(n.children.get(pos))
                    dest = layout.index(ref members, label.text.clone())
                    pos += 1
                }
                if dest < 0 || dest >= members.len() { return Err("invalid aggregate at {n.start}") }
                const offset = displacement(ref m, ref members, dest)?
                const v = body.load(operand(ref m, n.children.get(pos)))
                const member = members.borrow(dest)
                if scalar(member.ty.clone()) { body.line(" store v{v}, v{ptr}+{offset}") }
                else {
                    const dst = body.value("iadd_imm v{ptr}, {offset}")
                    const parts = shape(ref m, member.ty.clone())?
                    body.transfer(dst, v, parts.len())
                }
                pos += 1
                count += 1
            }
            if n.kind == "Record" && count < members.len() {
                const omitted = mir.defaults(ref m, i)
                for j in 0..omitted.len() {
                    const member = m.nodes.borrow(omitted.get(j))
                    const dest = layout.index(ref members, member.text.clone())
                    if dest < 0 || !scalar(m.types.get(omitted.get(j))) { return Err("unsupported default at {n.start}") }
                    const offset = displacement(ref m, ref members, dest)?
                    const v = body.load(member.children.get(2))
                    body.line(" store v{v}, v{ptr}+{offset}")
                    count += 1
                }
            }
            if count != members.len() { return Err("unsupported default fields at {n.start}") }
            if mir.destructor(ref m, ty.clone()) >= 0 {
                const live = body.value("iconst.i64 1")
                const flag = (fields.len() - 1) * 8
                body.line(" store v{live}, v{ptr}+{flag}")
            }
            body.save(i, ptr)
            body.line(" jump block{op.next}")
            continue
        }
        if (k == "Init" && m.modes.get(op.root) != "") || k == "Rebind" {
            var source = -1
            if k == "Init" { source = n.children.get(n.children.len() - 1) }
            if k == "Rebind" {
                const assignment = m.nodes.borrow(op.holder)
                source = assignment.children.get(1)
            }
            const ptr = body.load(operand(ref m, source))
            body.save(op.root, ptr)
            body.line(" jump block{op.next}")
            continue
        }
        if (k == "Init" || k == "Reserve") && !scalar(ty.clone()) {
            if k == "Init" {
                const fields = shape(ref m, ty.clone())?
                const dst = body.load(op.root)
                const src = body.load(operand(ref m, n.children.get(n.children.len() - 1)))
                body.transfer(dst, src, fields.len())
            }
            body.line(" jump block{op.next}")
            continue
        }
        var handled = k == "Reset" || k == "Jump" || k == "Dead" || k == "Reserve" || k == "Break" || k == "Continue"
        if k == "Logic" {
            const right = body.load(n.children.get(1))
            body.save(i, right)
            handled = true
        }
        if k == "Shared" || k == "Exclusive" || k == "Escape" {
            const offset = body.offset(op.root)
            var addr = -1
            if address >= 0 { addr = address }
            else {
                if m.modes.get(op.root) == "" && scalar(ty.clone()) { addr = body.value("stack_addr.i64 ss0+{offset}") }
                else { addr = body.load(op.root) }
            }
            body.save(i, addr)
            handled = true
        }
        if k == "Read" || k == "Move" {
            var v = body.load(op.root)
            if address >= 0 && scalar(ty.clone()) { v = body.value("load.i64 v{address}") }
            else {
                if !scalar(ty.clone()) {
                    if address >= 0 { v = address }
                    const fields = shape(ref m, ty.clone())?
                    const dst = body.storage(fields.len())
                    const original = m.types.get(op.root)
                    var words = fields.len()
                    if address < 0 && original != ty && semantic.closure_type(ref original) {
                        const targets = callable.targets(ref m, original.clone())
                        const offset = environment_offset(ref m, ty.clone(), targets.get(0))?
                        const previous = shape(ref m, original)?
                        words = previous.len()
                        const zero = body.value("iconst.i64 0")
                        for word in 1..fields.len() {
                            const delta = word * 8
                            body.line(" store v{zero}, v{dst}+{delta}")
                        }
                        body.transfer(dst, v, 1)
                        const from = body.value("iadd_imm v{v}, 8")
                        const to = body.value("iadd_imm v{dst}, {offset}")
                        body.transfer(to, from, words - 1)
                    } else { body.transfer(dst, v, words) }
                    if k == "Move" {
                        const zero = body.value("iconst.i64 0")
                        for j in 0..words {
                            const offset = j * 8
                            body.line(" store v{zero}, v{v}+{offset}")
                        }
                    }
                    v = dst
                } else { if m.modes.get(op.root) != "" { v = body.value("load.i64 v{v}") } }
            }
            body.save(i, v)
            if k == "Move" && ty == "string" {
                const zero = body.value("iconst.i64 0")
                if address >= 0 { body.line(" store v{zero}, v{address}") } else { body.save(op.root, zero) }
            }
            handled = true
        }
        if k == "DropLive" || k == "DropTemp" {
            var slot = op.root
            if k == "DropTemp" { slot = i }
            if address >= 0 && ty == "string" {
                const old = body.value("load.i64 v{address}")
                body.line(" call fn4(v{old})")
                body.line(" jump block{op.next}")
                continue
            }
            if !scalar(m.types.get(slot)) {
                var target = m.types.get(slot)
                var ptr = body.load(slot)
                if address >= 0 { target = ty.clone(); ptr = address }
                release_value(ref m, ref mut body, ref ids, ref mut fresh, ptr, target, 0)?
                body.line(" jump block{op.next}")
                continue
            }
            if op.path.len() == 0 && m.types.get(slot) == "string" && m.modes.get(slot) == "mut" {
                const location = body.load(slot)
                const old = body.value("load.i64 v{location}")
                body.line(" call fn4(v{old})")
                const empty = body.value("iconst.i64 0")
                body.line(" store v{empty}, v{location}")
                body.line(" jump block{op.next}")
                continue
            }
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
                const inst = instruction(assignment.kind.clone(), ty.clone())
                if inst == "" { return Err("unsupported assignment at {n.start}") }
                const old = body.load(i)
                if ty == "u128" || ty == "i128" { v = wide_math(ref mut body, inst, old, v, false)? }
                else {
                    v = body.math(inst, old, v, ref ty, false)
                    v = body.resize(v, ty.clone(), true)
                }
            }
            if address >= 0 && scalar(ty.clone()) { body.line(" store v{v}, v{address}") }
            else { if !scalar(ty.clone()) {
                const fields = shape(ref m, ty.clone())?
                var dst = body.load(op.root)
                if address >= 0 { dst = address }
                body.transfer(dst, v, fields.len())
            } else { if m.modes.get(op.root) != "" {
                const ptr = body.load(op.root)
                body.line(" store v{v}, v{ptr}")
            } else { body.save(op.root, v) } } }
            handled = true
        }
        if k == "Eval" && n.kind == "Interpolation" {
            if n.children.len() != 1 { return Err("unsupported positional format at {n.start}") }
            const arg = n.children.get(0)
            const input = m.types.get(arg)
            const value = body.load(operand(ref m, arg))
            var formatted = -1
            if input == "string" {
                const source = m.nodes.borrow(arg)
                if source.kind == "Text" || source.kind == "Call" || source.kind == "Unary.Move" { formatted = value }
                else {
                    formatted = body.value("call fn3(v{value})")
                    body.line(" trapz v{formatted}, user1")
                }
            }
            if input == "boolean" {
                const yes = body.value("global_value.i64 gv0")
                const no = body.value("global_value.i64 gv1")
                formatted = body.value("select v{value}, v{yes}, v{no}")
            }
            const spec = text.spec(ref n.text)
            if input == "char" {
                formatted = body.storage(1)
                body.line(" call fn24(v{value}, v{formatted})")
            }
            if floating(ref input) {
                var precision = spec.precision
                var style = spec.style
                if precision < 0 {
                    precision = 6
                    if style == 0 { precision = 15; if input == "f32" { precision = 7 } }
                } else { if style == 0 { style = 102 } }
                if style == 0 { style = 103 }
                const pattern = "%.{precision}"
                const raw = bytes.from_utf8(ref pattern)
                const format = body.storage(1)
                const zero = body.value("iconst.i64 0")
                body.line(" store v{zero}, v{format}")
                for j in 0..raw.len() + 1 {
                    var c = style
                    if j < raw.len() { c = raw.get(j) as int }
                    const code = body.value("iconst.i64 {c}")
                    body.line(" istore8 v{code}, v{format}+{j}")
                }
                var real = body.unpack(value, ref input)
                if input == "f32" { real = body.value("fpromote.f64 v{real}") }
                formatted = body.storage(50)
                const cap = body.value("iconst.i64 400")
                const count = body.value("call fn25(v{formatted}, v{cap}, v{format}, v{real})")
                const bad = body.value("icmp_imm uge v{count}, 400")
                body.line(" trapnz v{bad}, user1")
            }
            if (integral(ref input) && input != "char") || input == "u128" || input == "i128" {
                var signed = 1
                if unsigned(ref input) || input == "u128" { signed = 0 }
                const flag = body.value("iconst.i64 {signed}")
                if input != "u128" && input != "i128" && spec.style == 0 {
                    const buffer = body.storage(4)
                    formatted = body.value("call fn15(v{value}, v{flag}, v{buffer})")
                } else {
                    var radix = 10
                    if spec.style == 98 { radix = 2 }
                    if spec.style == 111 { radix = 8 }
                    if spec.style == 120 || spec.style == 88 { radix = 16 }
                    var alpha = 87
                    if spec.style == 88 { alpha = 55 }
                    const base = body.value("iconst.i64 {radix}")
                    const letters = body.value("iconst.i64 {alpha}")
                    const buffer = body.storage(17)
                    var lo = value
                    var hi = body.value("iconst.i64 0")
                    if input == "u128" || input == "i128" {
                        lo = body.value("load.i64 v{value}")
                        hi = body.value("load.i64 v{value}+8")
                    } else { if signed == 1 { hi = body.value("sshr_imm v{value}, 63") } }
                    formatted = body.value("call fn22(v{lo}, v{hi}, v{flag}, v{base}, v{letters}, v{buffer})")
                }
            }
            if formatted < 0 { return Err("unsupported interpolation of {input}") }
            if spec.width != 0 {
                const width = body.value("iconst.i64 {spec.width}")
                const padded = body.value("call fn23(v{formatted}, v{width})")
                if input == "string" { body.line(" call fn4(v{formatted})") }
                formatted = padded
            }
            body.save(i, formatted)
            body.line(" jump block{op.next}")
            continue
        }
        if k == "Eval" && n.kind == "Text" && n.children.len() > 0 {
            var chunks = List<int>.new()
            var lengths = List<int>.new()
            for j in 0..n.children.len() {
                const part = n.children.get(j)
                const id = body.constant(part)
                chunks.push(body.value("global_value.i64 gv{id}"))
                chunks.push(body.load(part))
            }
            const suffix = body.constant(i)
            chunks.push(body.value("global_value.i64 gv{suffix}"))
            var total = body.value("iconst.i64 1")
            for j in 0..chunks.len() {
                const chunk = chunks.get(j)
                const len = body.value("call fn12(v{chunk})")
                total = body.binary("uadd_overflow", total, len)
                lengths.push(len)
            }
            const allocation = body.value("call fn13(v{total})")
            body.line(" trapz v{allocation}, user1")
            var out = allocation
            for j in 0..chunks.len() {
                const chunk = chunks.get(j)
                const len = lengths.get(j)
                body.value("call fn14(v{out}, v{chunk}, v{len})")
                out = body.value("iadd v{out}, v{len}")
                if j % 2 == 1 {
                    const field = m.nodes.borrow(n.children.get(j / 2))
                    const spec = text.spec(ref field.text)
                    if spec.width != 0 || m.types.get(field.children.get(0)) == "string" { body.line(" call fn4(v{chunk})") }
                }
            }
            const zero = body.value("iconst.i8 0")
            body.line(" store v{zero}, v{out}")
            body.save(i, allocation)
            body.line(" jump block{op.next}")
            continue
        }
        if k == "Eval" && (ty == "u128" || ty == "i128" || (n.children.len() > 0 && (m.types.get(n.children.get(0)) == "u128" || m.types.get(n.children.get(0)) == "i128"))) {
            var value = -1
            if n.kind == "Number" {
                const halves = wide.halves(ref n.text)
                const lo = body.value("iconst.i64 {halves.0}")
                const hi = body.value("iconst.i64 {halves.1}")
                value = body.storage(2)
                body.line(" store v{lo}, v{value}")
                body.line(" store v{hi}, v{value}+8")
            } else {
                const input = m.types.get(n.children.get(0))
                const left = body.load(n.children.get(0))
                if n.kind == "Binary.As" {
                    if floating(ref input) || floating(ref ty) { return Err("unsupported wide float conversion") }
                    var v = -1
                    if input == "u128" || input == "i128" { v = body.value("load.i128 v{left}") }
                    else {
                        var ext = "sextend"
                        if unsigned(ref input) { ext = "uextend" }
                        v = body.value("{ext}.i128 v{left}")
                    }
                    if ty == "u128" || ty == "i128" {
                        if (input == "u128" && ty == "i128") || (input != "u128" && !unsigned(ref input) && ty == "u128") {
                            const z = body.value("iconst.i64 0")
                            const zero = body.value("uextend.i128 v{z}")
                            const bad = body.value("icmp slt v{v}, v{zero}")
                            body.line(" trapnz v{bad}, int_ovf")
                        }
                        value = body.storage(2)
                        body.line(" store v{v}, v{value}")
                    } else {
                        value = body.value("ireduce.i64 v{v}")
                        var ext = "sextend"
                        if unsigned(ref ty) { ext = "uextend" }
                        const restored = body.value("{ext}.i128 v{value}")
                        const bad = body.value("icmp ne v{v}, v{restored}")
                        body.line(" trapnz v{bad}, int_ovf")
                        if input == "u128" && !unsigned(ref ty) {
                            const negative = body.value("icmp_imm slt v{value}, 0")
                            body.line(" trapnz v{negative}, int_ovf")
                        }
                        value = body.resize(value, ty.clone(), true)
                    }
                } else {
                    if n.kind == "Unary.Minus" && ty == "i128" {
                        const source = m.nodes.borrow(n.children.get(0))
                        const bits = body.value("load.i128 v{left}")
                        const z = body.value("iconst.i64 0")
                        const zero = body.value("uextend.i128 v{z}")
                        var inst = "ssub_overflow"
                        if source.kind == "Number" { inst = "isub" }
                        const neg = body.binary(inst, zero, bits)
                        value = body.storage(2)
                        body.line(" store v{neg}, v{value}")
                    } else {
                    if n.children.len() != 2 { return Err("unsupported wide expression {n.kind}") }
                    const right = body.load(n.children.get(1))
                    value = wide_math(ref mut body, instruction(n.kind.clone(), input), left, right, ty == "boolean")?
                    }
                }
            }
            body.save(i, value)
            body.line(" jump block{op.next}")
            continue
        }
        if k == "Eval" {
            var v = -1
            if n.kind == "ResultValue" { v = body.load(start.site) }
            if n.kind == "Text" {
                const global_id = body.constant(i)
                const ptr = body.value("global_value.i64 gv{global_id}")
                v = body.value("call fn3(v{ptr})")
                body.line(" trapz v{v}, user1")
            }
            if n.kind == "Number" && !floating(ref ty) { v = body.value("iconst.i64 {n.text}") }
            if (n.kind == "Decimal" || n.kind == "Number") && floating(ref ty) {
                const global_id = body.constant(i)
                const addr = body.value("global_value.i64 gv{global_id}")
                const null = body.value("iconst.i64 0")
                var fn_id = 7
                if ty == "f32" { fn_id = 8 }
                const x = body.value("call fn{fn_id}(v{addr}, v{null})")
                v = body.pack(x, ref ty)
            }
            if n.kind == "Char" {
                const point = codepoint(ref n.text)
                v = body.value("iconst.i64 {point}")
            }
            if n.kind == "True" { v = body.value("iconst.i64 1") }
            if n.kind == "False" { v = body.value("iconst.i64 0") }
            if n.kind == "Unary.Minus" {
                const zero = body.value("iconst.i64 0")
                const operand = body.load(n.children.get(0))
                if floating(ref ty) {
                    const x = body.unpack(operand, ref ty)
                    const neg = body.value("fneg v{x}")
                    v = body.pack(neg, ref ty)
                } else {
                    const arg = m.nodes.borrow(n.children.get(0))
                    if arg.kind == "Number" && arg.text == "9223372036854775808" { v = operand }
                    else { v = body.binary("ssub_overflow", zero, operand) }
                }
            }
            if n.kind == "Unary.Tilde" {
                const arg = body.load(n.children.get(0))
                const inverted = body.value("bnot v{arg}")
                v = body.resize(inverted, ty.clone(), false)
            }
            if n.kind == "Unary.Bang" {
                const operand = body.load(n.children.get(0))
                v = body.value("bxor_imm v{operand}, 1")
            }
            var input = ""
            if n.children.len() > 0 { input = m.types.get(n.children.get(0)) }
            if n.kind == "Binary.As" {
                if !scalar(input.clone()) || !scalar(ty.clone()) { return Err("unsupported conversion at {n.start}") }
                const raw = body.load(n.children.get(0))
                v = body.convert(raw, ref input, ref ty)
            }
            const inst = instruction(n.kind.clone(), input.clone())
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
                } else { v = body.math(inst, a, b, ref input, ty == "boolean") }
                if ty == "boolean" { v = body.value("uextend.i64 v{v}") }
            }
            if v < 0 { return Err("unsupported expression {n.kind} at {n.start}") }
            if n.kind != "Number" { v = body.resize(v, ty.clone(), true) }
            body.save(i, v)
            handled = true
        }
        if k == "Call" {
            const target = m.targets.get(i)
            if target < 0 {
                const head = m.nodes.borrow(n.children.get(0))
                var method = head.text.clone()
                if head.kind == "Field" { const member = m.nodes.borrow(head.children.get(1)); method = member.text.clone() }
                if method == "assert" || method == "assert_eq" || method == "assert_ne" {
                    const first = n.children.get(1)
                    var valid = body.load(first)
                    if method != "assert" {
                        const second = n.children.get(2)
                        const right = body.load(second)
                        const input = m.types.get(first)
                        var comparison = "Binary.Equal"
                        if method == "assert_ne" { comparison = "Binary.NotEqual" }
                        const inst = instruction(comparison, input.clone())
                        if input == "string" {
                            const cmp = body.value("call fn6(v{valid}, v{right})")
                            const zero = body.value("iconst.i32 0")
                            valid = body.binary(inst, cmp, zero)
                            for pos in 1..3 {
                                const id = n.children.get(pos)
                                const arg = m.nodes.borrow(id)
                                if arg.kind == "Text" || arg.kind == "Call" {
                                    const ptr = body.load(id)
                                    body.line(" call fn4(v{ptr})")
                                }
                            }
                        } else {
                            if input == "i128" || input == "u128" {
                                valid = wide_math(ref mut body, inst, valid, right, true)?
                            } else {
                                if !scalar(input.clone()) { return Err("unsupported assertion type {input}") }
                                valid = body.math(inst, valid, right, ref input, true)
                            }
                        }
                    }
                    body.line(" trapz v{valid}, user6")
                    body.line(" jump block{op.next}")
                    continue
                }
                if method == "$key_hash" {
                    const arg = n.children.get(1)
                    const key = m.types.get(arg)
                    const address_key = body.load(operand(ref m, arg))
                    var bits = body.value("load.i64 v{address_key}")
                    if key == "string" { bits = body.value("call fn21(v{bits})") }
                    if key == "u128" || key == "i128" {
                        const top = body.value("load.i64 v{address_key}+8")
                        const rotated = body.value("rotl_imm v{top}, 29")
                        bits = body.value("bxor v{bits}, v{rotated}")
                    }
                    if key == "number" { bits = body.value("band_imm v{bits}, 9223372036854775807") }
                    if key == "f32" { bits = body.value("band_imm v{bits}, 2147483647") }
                    const a = body.value("ushr_imm v{bits}, 30")
                    const b = body.value("bxor v{bits}, v{a}")
                    const c = body.value("imul_imm v{b}, -4658895280553007687")
                    const d = body.value("ushr_imm v{c}, 27")
                    const e = body.value("bxor v{c}, v{d}")
                    const folded = body.value("imul_imm v{e}, -7723592293110705685")
                    const g = body.value("ushr_imm v{folded}, 31")
                    const mixed = body.value("bxor v{folded}, v{g}")
                    const hash_index = body.value("band_imm v{mixed}, 9223372036854775807")
                    body.save(i, hash_index)
                    body.line(" jump block{op.next}")
                    continue
                }
                if method == "$take_utf8" || method == "$byte_count" || method == "$string_data" || method == "$join_strings" {
                    const arg = body.load(operand(ref m, n.children.get(1)))
                    var value = arg
                    if method != "$take_utf8" { value = body.value("load.i64 v{arg}") }
                    if method == "$byte_count" { value = body.value("call fn12(v{value})") }
                    if method == "$join_strings" {
                        const other = body.load(operand(ref m, n.children.get(2)))
                        const b = body.value("load.i64 v{other}")
                        const first = body.value("call fn12(v{value})")
                        const second = body.value("call fn12(v{b})")
                        const one = body.value("iconst.i64 1")
                        const suffix = body.binary("uadd_overflow", second, one)
                        const total = body.binary("uadd_overflow", first, suffix)
                        const dst = body.value("call fn13(v{total})")
                        body.line(" trapz v{dst}, user1")
                        body.value("call fn14(v{dst}, v{value}, v{first})")
                        const tail = body.value("iadd v{dst}, v{first}")
                        body.value("call fn14(v{tail}, v{b}, v{suffix})")
                        value = dst
                    }
                    body.save(i, value)
                    body.line(" jump block{op.next}")
                    continue
                }
                if head.kind == "Field" && container.heap(m.types.get(head.children.get(0))) {
                    const base = head.children.get(0)
                    const descriptor = body.load(base)
                    const owner = m.types.get(base)
                    const part = container.slot(owner.clone(), 1)
                    const list = container.family(owner.clone()) == "List"
                    const parts = shape(ref m, part.0.clone())?
                    const width = parts.len() * 8
                    const stride = body.value("iconst.i64 {width}")
                    if method == "pop" {
                        const dst = body.storage(1 + parts.len())
                        const len = body.value("load.i64 v{descriptor}+8")
                        const some = fresh
                        const none = fresh + 1
                        const done = fresh + 2
                        fresh += 3
                        const zero = body.value("iconst.i64 0")
                        body.line(" brif v{len}, block{some}, block{none}")
                        body.line("block{none}:")
                        const tag = body.value("iconst.i64 1")
                        body.line(" store v{tag}, v{dst}")
                        for word in 0..parts.len() {
                            const delta = (word + 1) * 8
                            body.line(" store v{zero}, v{dst}+{delta}")
                        }
                        body.line(" jump block{done}")
                        body.line("block{some}:")
                        const last = body.value("iadd_imm v{len}, -1")
                        const ptr = body.value("call fn18(v{descriptor}, v{last}, v{stride})")
                        const payload = body.value("iadd_imm v{dst}, 8")
                        body.transfer(payload, ptr, parts.len())
                        body.line(" store v{last}, v{descriptor}+8")
                        body.line(" store v{zero}, v{dst}")
                        body.line(" jump block{done}")
                        body.line("block{done}:")
                        body.save(i, dst)
                        body.line(" jump block{op.next}")
                        continue
                    }
                    if method == "len" || method == "is_empty" {
                        var len = body.value("load.i64 v{descriptor}+8")
                        if method == "is_empty" {
                            const empty = body.value("icmp_imm eq v{len}, 0")
                            len = body.value("uextend.i64 v{empty}")
                        }
                        body.save(i, len)
                    } else { if method == "clear" {
                        clear_elements(ref m, ref mut body, ref ids, ref mut fresh, descriptor, part.0.clone(), 0)?
                    } else { if method == "push" {
                        const value = body.load(operand(ref m, n.children.get(1)))
                        append_element(ref m, ref mut body, descriptor, value, part.0.clone())?
                    } else {
                        var subscript = -1
                        if list { subscript = body.load(n.children.get(1)) }
                        else { subscript = body.value("iconst.i64 0") }
                        const ptr = body.value("call fn18(v{descriptor}, v{subscript}, v{stride})")
                        if method == "borrow" || method == "borrow_mut" { body.save(i, ptr) }
                        else { if method == "set" {
                            const value = body.load(operand(ref m, n.children.get(n.children.len() - 1)))
                            release_value(ref m, ref mut body, ref ids, ref mut fresh, ptr, part.0.clone(), 0)?
                            if scalar(part.0.clone()) { body.line(" store v{value}, v{ptr}") }
                            else { body.transfer(ptr, value, parts.len()) }
                        } else {
                            if method != "get" && method != "into_inner" { return Err("unsupported container method {method}") }
                            var value = ptr
                            if scalar(part.0.clone()) { value = body.value("load.i64 v{ptr}") }
                            if method == "into_inner" {
                                if !scalar(part.0.clone()) {
                                    value = body.storage(parts.len())
                                    body.transfer(value, ptr, parts.len())
                                }
                                body.line(" call fn4(v{ptr})")
                            } else { value = copy_value(ref m, ref mut body, value, part.0.clone(), ref mut fresh, 0)? }
                            body.save(i, value)
                        } }
                    } } }
                    body.line(" jump block{op.next}")
                    continue
                }
                if n.children.len() != 2 { return Err("unsupported builtin {method} at {n.start}") }
                const arg = n.children.get(1)
                const value = m.nodes.borrow(arg)
                const v = body.load(arg)
                if method == "new" && ty == "string" && value.kind == "Text" { body.save(i, v) }
                else {
                    if method != "println" && method != "$println" { return Err("unsupported builtin {method} at {n.start}") }
                    const input = m.types.get(arg)
                    if input == "char" || input == "boolean" {
                        if input == "char" { body.line(" call fn9(v{v})") }
                        else {
                            const yes = body.value("global_value.i64 gv0")
                            const no = body.value("global_value.i64 gv1")
                            const text = body.value("select v{v}, v{yes}, v{no}")
                            body.value("call fn5(v{text})")
                        }
                    } else { if integral(ref input) {
                        if unsigned(ref input) {
                            body.line(" call fn1(v{v})")
                            const lf = body.value("iconst.i32 10")
                            body.value("call fn0(v{lf})")
                        } else { body.line(" call fn2(v{v})") }
                    }
                    else {
                        if input != "string" { return Err("unsupported print type {input}") }
                        body.value("call fn5(v{v})")
                        if value.kind == "Text" || value.kind == "Call" { body.line(" call fn4(v{v})") }
                    } }
                }
            } else {
                const callee = ids.get(target)
                if callee < 0 { return Err("unresolved call at {n.start}") }
                var args = ""
                var out = -1
                if ty != "void" && !scalar(ty.clone()) && m.modes.get(i) == "" {
                    const fields = shape(ref m, ty.clone())?
                    out = body.storage(fields.len())
                    args = "v{out}"
                }
                const function = m.nodes.borrow(target)
                if function.kind == "Method" && function.children.len() > 1 {
                    const receiver = m.nodes.borrow(function.children.get(1))
                    if receiver.kind == "Parameter" && receiver.text == "self" {
                        const head = m.nodes.borrow(n.children.get(0))
                        if head.kind != "Field" { return Err("missing receiver at {n.start}") }
                        const v = body.load(head.children.get(0))
                        if args != "" { args = "{args}, " }
                        args = "{args}v{v}"
                    }
                }
                for j in 1..n.children.len() {
                    const v = body.load(operand(ref m, n.children.get(j)))
                    if args != "" { args = "{args}, " }
                    args = "{args}v{v}"
                }
                const call = "call fn{callee}({args})"
                if ty == "void" || out >= 0 { body.line(" {call}"); if out >= 0 { body.save(i, out) } }
                else { const v = body.value(call); body.save(i, v) }
            }
            handled = true
        }
        if !handled { return Err("unsupported MIR {k} at {n.start}") }
        body.line(" jump block{op.next}")
    }
    body.line("}}")
    var symbols = ""
    for j in 0..body.globals.len() {
        const addr = data_ids.get(body.globals.get(j))
        if addr < 0 { return Err("missing constant in {f.text}") }
        const id = j + 4
        symbols = "{symbols} gv{id} = symbol u1:{addr}\n"
    }
    const size = (body.nodes.len() + 1) * 8
    return Ok("function %body{sig} {{\n ss0 = explicit_slot {size}\n{body.slots}{imports}{symbols}{body.finish()}")
}

-- Build the four UTF-8 output paths once per object.
declare char_writer(buffered:boolean):string {
    var writer = Body { varcode:"function %write_char(i64) {{\n sig0 = (i32) -> i32\n fn0 = u0:0 sig0\nblock0(v0: i64):\n"; serial:1; slots:""; next_slot:1; nodes:List<int>.new(); globals:List<int>.new(); chunks:List<string>.new(); lines:0; recursive:List<Recursive>.new() }
    if buffered {
        writer.varcode = "function %encode(i64,i64) {{\nblock0(v0:i64,v1:i64):\n v2 = iconst.i64 0\n store v2, v1\n brif v0, block10, block11\nblock11:\n v3 = iconst.i16 12380\n store v3, v1\n return\nblock10:\n"
        writer.serial = 4
    }
    var limit = 128
    for size in 1..5 {
        const block = size + 4
        if size < 4 {
            const fits = writer.value("icmp_imm ult v0, {limit}")
            writer.line(" brif v{fits}, block{block}, block{size}")
            if size == 1 { limit = 2048 } else { limit = 65536 }
        } else { writer.line(" jump block{block}") }
        writer.line("block{block}:")
        var remaining = size
        while remaining > 0 {
            remaining -= 1
            const shift = remaining * 6
            var byte = writer.value("ushr_imm v0, {shift}")
            if size > 1 {
                var prefix = 128
                if remaining + 1 == size {
                    if size == 2 { prefix = 192 }
                    if size == 3 { prefix = 224 }
                    if size == 4 { prefix = 240 }
                } else { byte = writer.value("band_imm v{byte}, 63") }
                byte = writer.value("bor_imm v{byte}, {prefix}")
            }
            if buffered {
                const offset = size - remaining - 1
                writer.line(" istore8 v{byte}, v1+{offset}")
            } else {
                const arg = writer.value("ireduce.i32 v{byte}")
                writer.value("call fn0(v{arg})")
            }
        }
        writer.line(" jump block9")
        if size < 4 { writer.line("block{size}:") }
    }
    writer.line("block9:")
    if !buffered {
        const lf = writer.value("iconst.i32 10")
        writer.value("call fn0(v{lf})")
    }
    writer.line(" return\n}}")
    return writer.finish()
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
    if clif.symbol(h, "strtod", "(i64, i64) -> f64", 1) != 7 { return Err(clif.error()) }
    if clif.symbol(h, "strtof", "(i64, i64) -> f32", 1) != 8 { return Err(clif.error()) }
    imports = "{imports} sig7 = (i64, i64) -> f64\n fn7 = u0:7 sig7\n sig8 = (i64, i64) -> f32\n fn8 = u0:8 sig8\n"
    if clif.symbol(h, "kd_char", "(i64)", 0) != 9 { return Err(clif.error()) }
    if clif.define(h, 9, char_writer(false)) < 0 { return Err(clif.error()) }
    if clif.data(h, "kd_true", "true") != 0 || clif.data(h, "kd_false", "false") != 1 { return Err(clif.error()) }
    imports = "{imports} fn9 = u0:9 sig1\n gv0 = symbol u1:0\n gv1 = symbol u1:1\n"
    if clif.symbol(h, "write", "(i32, i64, i64) -> i64", 1) != 10 { return Err(clif.error()) }
    if clif.symbol(h, "abort", "()", 1) != 11 { return Err(clif.error()) }
    if clif.data(h, "kd_bounds", "array index out of bounds\n") != 2 { return Err(clif.error()) }
    imports = "{imports} sig10 = (i32, i64, i64) -> i64\n fn10 = u0:10 sig10\n sig11 = ()\n fn11 = u0:11 sig11\n gv2 = symbol u1:2\n"
    if clif.symbol(h, "strlen", "(i64) -> i64", 1) != 12 { return Err(clif.error()) }
    if clif.data(h, "kd_newline", "\n") != 3 { return Err(clif.error()) }
    imports = "{imports} fn12 = u0:12 sig3\n gv3 = symbol u1:3\n"
    if clif.symbol(h, "malloc", "(i64) -> i64", 1) != 13 { return Err(clif.error()) }
    if clif.symbol(h, "memcpy", "(i64, i64, i64) -> i64", 1) != 14 { return Err(clif.error()) }
    if clif.symbol(h, "kd_decimal", "(i64, i64, i64) -> i64", 0) != 15 { return Err(clif.error()) }
    if clif.define(h, 15, text.decimal()) < 0 { return Err(clif.error()) }
    imports = "{imports} fn13 = u0:13 sig3\n sig14 = (i64, i64, i64) -> i64\n fn14 = u0:14 sig14\n fn15 = u0:15 sig14\n"
    if clif.symbol(h, "realloc", "(i64, i64) -> i64", 1) != 16 { return Err(clif.error()) }
    if clif.symbol(h, "kd_append", "(i64, i64) -> i64", 0) != 17 { return Err(clif.error()) }
    if clif.symbol(h, "kd_element", "(i64, i64, i64) -> i64", 0) != 18 { return Err(clif.error()) }
    if clif.symbol(h, "kd_clear", "(i64, i64)", 0) != 19 { return Err(clif.error()) }
    if clif.define(h, 17, heap.append()) < 0 || clif.define(h, 18, heap.element()) < 0 || clif.define(h, 19, heap.clear()) < 0 { return Err(clif.error()) }
    imports = "{imports} sig16 = (i64, i64) -> i64\n fn16 = u0:16 sig16\n fn17 = u0:17 sig16\n fn18 = u0:18 sig14\n sig19 = (i64, i64)\n fn19 = u0:19 sig19\n"
    if clif.symbol(h, "kd_multiply", "(i64, i64, i64)", 0) != 20 { return Err(clif.error()) }
    if clif.define(h, 20, wide.multiply()) < 0 { return Err(clif.error()) }
    imports = "{imports} sig20 = (i64, i64, i64)\n fn20 = u0:20 sig20\n"
    if clif.symbol(h, "kd_hash_text", "(i64) -> i64", 0) != 21 { return Err(clif.error()) }
    const hash_text = "function %hash_text(i64) -> i64 {{\nblock0(v0: i64):\n v1 = iconst.i64 5381\n jump block1(v0, v1)\nblock1(v2: i64, v3: i64):\n v4 = uload8.i64 v2\n brif v4, block2, block3\nblock2:\n v5 = imul_imm v3, 33\n v6 = iadd v5, v4\n v7 = iadd_imm v2, 1\n jump block1(v7, v6)\nblock3:\n return v3\n}}"
    if clif.define(h, 21, hash_text) < 0 { return Err(clif.error()) }
    imports = "{imports} fn21 = u0:21 sig3\n"
    if clif.symbol(h, "kd_radix", "(i64,i64,i64,i64,i64,i64) -> i64", 0) != 22 { return Err(clif.error()) }
    if clif.define(h, 22, text.radix()) < 0 { return Err(clif.error()) }
    if clif.symbol(h, "kd_pad", "(i64,i64) -> i64", 0) != 23 { return Err(clif.error()) }
    if clif.define(h, 23, text.padding()) < 0 { return Err(clif.error()) }
    if clif.symbol(h, "kd_encode", "(i64,i64)", 0) != 24 { return Err(clif.error()) }
    if clif.define(h, 24, char_writer(true)) < 0 { return Err(clif.error()) }
    if clif.symbol(h, "strfromd", "(i64,i64,i64,f64) -> i32", 1) != 25 { return Err(clif.error()) }
    imports = "{imports} sig22 = (i64,i64,i64,i64,i64,i64) -> i64\n fn22 = u0:22 sig22\n fn23 = u0:23 sig16\n fn24 = u0:24 sig19\n sig25 = (i64,i64,i64,f64) -> i32\n fn25 = u0:25 sig25\n"
    var data_ids = List<int>.new()
    for j in 0..m.nodes.len() { data_ids.push(-1) }
    for j in 0..m.nodes.len() {
        const literal = m.nodes.borrow(j)
        const ty = m.types.get(j)
        if (literal.kind == "Decimal" || literal.kind == "Number") && floating(ref ty) {
            const addr = clif.data(h, "float_{j}", literal.text.clone())
            if addr < 0 { return Err(clif.error()) }
            data_ids.set(j, addr)
            continue
        }
        if literal.kind != "Text" { continue }
        const raw = bytes.from_utf8(ref literal.text)
        if raw.len() < 2 { return Err("invalid string at {literal.start}") }
        var begin = 1
        for pos in 0..literal.children.len() {
            const part = literal.children.get(pos)
            const field = m.nodes.borrow(part)
            if field.children.len() != 1 { return Err("unsupported positional format at {field.start}") }
            const prefix = text.decode(ref raw, begin, field.start - literal.start)?
            const addr = clif.data(h, "prefix_{part}", prefix)
            if addr < 0 { return Err(clif.error()) }
            data_ids.set(part, addr)
            begin = field.end - literal.start
        }
        const data = clif.data(h, "str_{j}", text.decode(ref raw, begin, raw.len() - 1)?)
        if data < 0 { return Err(clif.error()) }
        data_ids.set(j, data)
    }
    var ids = List<int>.new()
    for i in 0..m.nodes.len() { ids.push(-1) }
    for i in 0..m.nodes.len() {
        const decl = m.nodes.borrow(i)
        if decl.kind != "Foreign" { continue }
        const symbol = m.nodes.borrow(decl.children.get(0))
        const sig = external(ref m, i)?
        var id = runtime_import(symbol.text.clone(), sig.clone())
        if id < 0 {
            id = clif.symbol(h, symbol.text.clone(), sig.clone(), 1)
            if id < 0 { return Err(clif.error()) }
            imports = "{imports} sig{id} = {sig}\n fn{id} = u0:{id} sig{id}\n"
        }
        ids.set(i, id)
    }
    var found = false
    for pc in 0..graph.len() {
        const op = graph.borrow(pc)
        if op.kind != "Entry" { continue }
        const f = m.nodes.borrow(op.site)
        const sig = signature(ref m, op.site)?
        var name = "kd_{op.site}"
        if f.text == "main" || f.text == "M0$main" { name = "main"; found = true }
        const id = clif.symbol(h, name, sig.clone(), 0)
        if id < 0 { return Err(clif.error()) }
        ids.set(op.site, id)
        imports = "{imports} sig{id} = {sig}\n fn{id} = u0:{id} sig{id}\n"
    }
    var callbacks = List<int>.new()
    for i in 0..m.nodes.len() { callbacks.push(-1) }
    for pc in 0..graph.len() {
        const op = graph.borrow(pc)
        if op.kind != "Callback" { continue }
        const target = m.targets.get(op.site)
        var id = callbacks.get(target)
        if id < 0 {
            const sig = external(ref m, target)?
            id = clif.symbol(h, "kd_callback_{target}", sig.clone(), 0)
            if id < 0 { return Err(clif.error()) }
            const source = wrapper(ref m, target, ids.get(target), ref imports)?
            if clif.define(h, id, source) < 0 { return Err(clif.error()) }
            imports = "{imports} sig{id} = {sig}\n fn{id} = u0:{id} sig{id}\n"
            callbacks.set(target, id)
        }
        ids.set(op.site, id)
    }
    if !found {
        var tests = List<int>.new()
        for i in 0..m.nodes.len() {
            const node = m.nodes.borrow(i)
            if node.kind == "Function" && node.text == "$test" { tests.push(i) }
        }
        if tests.len() == 0 { return Err("missing main") }
        const atoi = clif.symbol(h, "atoi", "(i64) -> i32", 1)
        const entry = clif.symbol(h, "main", "(i32, i64) -> i32", 0)
        if atoi < 0 || entry < 0 { return Err(clif.error()) }
        var code = "function %tests(i32, i64) -> i32 {{{imports} fn{atoi} = u0:{atoi} sig5\nblock0(v0: i32, v1: i64):\n v2 = icmp_imm eq v0, 2\n trapz v2, user7\n v3 = load.i64 v1+8\n v4 = call fn{atoi}(v3)\n v5 = iconst.i32 0\n"
        for j in 0..tests.len() {
            const id = tests.get(j)
            const callee = ids.get(id)
            const yes = 2 * j + 1
            const no = yes + 1
            const flag = 6 + j
            code = "{code} v{flag} = icmp_imm eq v4, {id}\n brif v{flag}, block{yes}, block{no}\nblock{yes}:\n call fn{callee}()\n return v5\nblock{no}:\n"
        }
        if clif.define(h, entry, "{code} trap user7\n}}") < 0 { return Err(clif.error()) }
    }
    -- A recursive payload behind List or Box needs an actual recursive
    -- call at runtime instead of unbounded expansion while emitting IR.
    var recursive = List<Recursive>.new()
    for i in 0..m.nodes.len() {
        const decl = m.nodes.borrow(i)
        if decl.kind != "RecordDecl" && decl.kind != "Enum" { continue }
        const ty = decl.text.clone()
        var needed = false
        for j in 1..decl.children.len() {
            const member = m.nodes.borrow(decl.children.get(j))
            if member.kind != "Member" && member.kind != "Variant" { continue }
            var pos = 0
            while pos < member.children.len() {
                var id = decl.children.get(j)
                if member.kind == "Variant" { id = member.children.get(pos) }
                const input = m.types.get(id)
                if input == "List<{ty}>" || input == "Box<{ty}>" { needed = true }
                if member.kind == "Member" { break }
                pos += 1
            }
        }
        if !needed { continue }
        const release = clif.symbol(h, "kd_release_{i}", "(i64)", 0)
        const copy = clif.symbol(h, "kd_copy_{i}", "(i64, i64)", 0)
        if release < 0 || copy < 0 { return Err(clif.error()) }
        imports = "{imports} fn{release} = u0:{release} sig1\n fn{copy} = u0:{copy} sig19\n"
        recursive.push(Recursive { ty:ty; release:release; copy:copy })
    }
    for j in 0..recursive.len() {
        const helper = recursive.get(j)
        const fields = shape(ref m, helper.ty.clone())?
        var body = Body { varcode:"block0(v0: i64):\n"; serial:1; slots:""; next_slot:1; nodes:List<int>.new(); globals:List<int>.new(); chunks:List<string>.new(); lines:0; recursive:recursive.clone() }
        var fresh = 1
        release_value(ref m, ref mut body, ref ids, ref mut fresh, 0, helper.ty.clone(), 0)?
        const drop_ir = "function %release(i64) {{{body.slots}{imports}{body.finish()} return\n}}"
        if clif.define(h, helper.release, drop_ir) < 0 { return Err(clif.error()) }
        var writer = Body { varcode:"block0(v0: i64, v1: i64):\n"; serial:2; slots:""; next_slot:1; nodes:List<int>.new(); globals:List<int>.new(); chunks:List<string>.new(); lines:0; recursive:recursive.clone() }
        const value = copy_value(ref m, ref mut writer, 0, helper.ty.clone(), ref mut fresh, 0)?
        writer.transfer(1, value, fields.len())
        const copy_ir = "function %copy(i64, i64) {{{writer.slots}{imports}{writer.finish()} return\n}}"
        if clif.define(h, helper.copy, copy_ir) < 0 { return Err(clif.error()) }
    }
    for pc in 0..graph.len() {
        const op = graph.borrow(pc)
        if op.kind != "Entry" { continue }
        const decl = m.nodes.borrow(op.site)
        match lower(ref m, ref graph, pc, ref imports, ref ids, ref data_ids, ref recursive) {
            case Err(e) { return Err("{decl.file}:{decl.start} {decl.text}: {e}") }
            case Ok(source) {
                if clif.define(h, ids.get(op.site), source) < 0 {
                    const reason = clif.error()
                    return Err("{decl.file}:{decl.start} {decl.text}: {reason}")
                }
            }
        }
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
