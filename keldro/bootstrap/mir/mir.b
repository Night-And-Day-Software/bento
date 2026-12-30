@bake("../semantic/ffi.b")
@bake("../semantic/container.b")
@bake("../semantic/semantic.b")

-- One instruction per control-flow vertex. A place is a declaration plus
-- projections. Holder identifies the binding or call retaining a loan.
pub struct Op {
    pub kind:string
    pub site:int
    pub root:int
    pub path:List<string>
    pub holder:int
    pub next:int
    pub other:int
}

declare kind(m:ref semantic.Module, i:int):string {
    if i < 0 { return "" }
    const n = m.nodes.borrow(i)
    return n.kind.clone()
}
declare child(m:ref semantic.Module, i:int, j:int):int {
    if i < 0 { return -1 }
    const n = m.nodes.borrow(i)
    if j < 0 || j >= n.children.len() { return -1 }
    return n.children.get(j)
}
declare emit(g:ref mut List<Op>, k:string, i:int, next:int, other:int):int {
    g.push(Op { kind:k; site:i; root:-1; path:List<string>.new(); holder:-1; next:next; other:other })
    return g.len() - 1
}
pub declare destructor(m:ref semantic.Module, ty:string):int {
    for j in 0..m.destructors.len() {
        const method = m.destructors.get(j)
        if m.types.get(child(ref m, method, 1)) == ty { return method }
    }
    return -1
}
-- Walk the finite graph of type shapes without expanding shared fields repeatedly.
declare owned(m:ref semantic.Module, ty:string):boolean {
    var pending = List<string>.new()
    pending.push(ty)
    var pos = 0
    while pos < pending.len() {
        const name = pending.get(pos)
        var visited = false
        for j in 0..pos { if pending.get(j) == name { visited = true; break } }
        pos += 1
        if visited || name == "" { continue }
        if name == "boolean" || name == "char" || semantic.numeric(ref name) || ffi.pointer(name.clone()) { continue }
        if name == "string" || container.heap(name.clone()) || container.exclusive(name.clone()) { return true }
        if destructor(ref m, name.clone()) >= 0 { return true }
        -- Expanding recursive specializations cannot prove copyability.
        if pos > m.nodes.len() + 128 { return true }
        const family = container.family(name.clone())
        -- Only the environment contributes storage, never the argument
        -- and result types. Erased signatures share all converted layouts.
        if family == "fn" || family == "fnmut" || (family == "" && name != "" && semantic.closure_type(ref name)) {
            for idx in 0..m.dispatch.len() {
                const target = m.dispatch.borrow(idx)
                if target.signature == name && kind(ref m, target.body) == "Closure" {
                    pending.push(m.types.get(target.body))
                }
            }
            for idx in 0..m.captures.len() {
                const j = m.captures.get(idx)
                const slot = m.nodes.borrow(j)
                if m.types.get(slot.children.get(0)) != name { continue }
                if slot.mode == "mut" { return true }
                if slot.mode == "" { pending.push(m.types.get(j)) }
            }
            continue
        }
        if family == "[" || family == "(" {
            var index = 1
            loop {
                const part = container.slot(name.clone(), index)
                if part.0 == "" { break }
                pending.push(part.0)
                if family == "[" { break }
                index += 1
            }
            continue
        }
        if family == "Option" || family == "Result" {
            for j in 1..3 {
                const slot = container.slot(name.clone(), j)
                if slot.1 == "" { pending.push(slot.0) }
            }
            continue
        }
        for i in 0..m.nodes.len() {
            if family != "" && kind(ref m, i) == "RecordDecl" && m.types.get(i) == family {
                const params = semantic.parameters(ref m, i)
                const args = container.arguments(name.clone(), params.len())
                const decl = m.nodes.borrow(i)
                for j in 1..decl.children.len() {
                    const f = decl.children.get(j)
                    if kind(ref m, f) != "Member" || m.modes.get(f) == "ref" { continue }
                    if m.modes.get(f) == "mut" { return true }
                    pending.push(container.substitute(m.types.get(f), ref params, ref args))
                }
                break
            }
            if m.types.get(i) != name { continue }
            if family != "" && kind(ref m, i) != "Variant" { continue }
            const n = m.nodes.borrow(i)
            const record = n.kind == "RecordDecl"
            const variant = n.kind == "Variant"
            if !record && !variant && n.kind != "Type" && n.kind != "Array" && n.kind != "Tuple" { continue }
            for j in 0..n.children.len() {
                const f = n.children.get(j)
                const tag = kind(ref m, f)
                if record && tag != "Member" { continue }
                if variant && tag != "Parameter" { continue }
                if n.kind == "Type" && tag != "Type" { continue }
                if m.modes.get(f) == "mut" { return true }
                if m.modes.get(f) != "ref" { pending.push(m.types.get(f)) }
            }
            if !variant && (record || n.kind != "Type" || n.children.len() > 1) { break }
        }
    }
    return false
}
declare place(m:ref semantic.Module, g:ref mut List<Op>, i:int, action:string, holder:int, next:int):int {
    var p = i
    var path = List<string>.new()
    while kind(ref m, p) == "Field" || kind(ref m, p) == "Index" {
        const parent = child(ref m, p, 0)
        if kind(ref m, p) == "Index" && container.family(m.types.get(parent)) == "List" {
            p = parent
            continue
        }
        const field = m.nodes.borrow(child(ref m, p, 1))
        if kind(ref m, p) == "Index" && field.kind != "Number" { path.push("*") }
        else { path.push(field.text.clone()) }
        p = child(ref m, p, 0)
    }
    if kind(ref m, p) != "Id" { return expr(ref m, ref mut g, p, "Read", -1, next) }
    const root = m.targets.get(p)
    if root < 0 || kind(ref m, root) == "Function" || kind(ref m, root) == "Import" || kind(ref m, root) == "Enum" || kind(ref m, root) == "RecordDecl" { return next }
    var after = next
    var k = action
    if k == "Take" {
        k = "Read"
        const list_read = kind(ref m, i) == "Index" && container.heap(m.types.get(child(ref m, i, 0)))
        if list_read && m.modes.get(i) == "" && owned(ref m, m.types.get(i)) { after = emit(ref mut g, "CopyElement", i, next, -1) }
        const shared = kind(ref m, i) == "Field" && m.modes.get(i) == "ref"
        if !list_read && !shared && owned(ref m, m.types.get(i)) { k = "Move" }
    }
    const writing = k == "Write" || k == "Rebind"
    g.push(Op { kind:k; site:i; root:root; path:path; holder:holder; next:after; other:-1 })
    const at = g.len() - 1
    if writing { return at }
    return indices(ref m, ref mut g, i, at)
}
declare indices(m:ref semantic.Module, g:ref mut List<Op>, i:int, next:int):int {
    var at = next
    var p = i
    while (kind(ref m, p) == "Field" || kind(ref m, p) == "Index") {
        if kind(ref m, p) == "Index" { at = expr(ref m, ref mut g, child(ref m, p, 1), "Read", -1, at) }
        p = child(ref m, p, 0)
    }
    return at
}

-- Build backwards from a continuation, preserving left-to-right evaluation.
pub declare defaults(m:ref semantic.Module, i:int):List<int> {
    var out = List<int>.new()
    const decl = m.nodes.borrow(m.targets.get(i))
    const literal = m.nodes.borrow(i)
    for j in 1..decl.children.len() {
        const id = decl.children.get(j)
        const member = m.nodes.borrow(id)
        if member.kind != "Member" || member.children.len() < 3 { continue }
        var explicit = false
        var pos = 1
        while pos < literal.children.len() {
            if m.targets.get(literal.children.get(pos)) == id { explicit = true; break }
            pos += 2
        }
        if !explicit { out.push(id) }
    }
    return out
}

declare expr(m:ref semantic.Module, g:ref mut List<Op>, i:int, action:string, holder:int, next:int):int {
    if i < 0 { return next }
    const n = m.nodes.borrow(i)
    const k = n.kind.clone()
    const a = child(ref m, i, 0)
    if (k == "Id" || k == "Field") && kind(ref m, m.targets.get(i)) == "Variant" { return emit(ref mut g, "Unit", i, next, -1) }
    if k == "Id" && m.targets.get(i) < 0 && (n.text == "none" || n.text == "None") { return emit(ref mut g, "Unit", i, next, -1) }
    if k == "Id" && kind(ref m, m.targets.get(i)) == "Function" {
        return emit(ref mut g, "FunctionValue", i, next, -1)
    }
    if k == "Id" || k == "Index" || k == "Field" { return place(ref m, ref mut g, i, action, holder, next) }
    if k == "Binary.As" && (ffi.pointer(m.types.get(a)) || ffi.pointer(m.types.get(i))) {
        const cast = emit(ref mut g, "RawCast", i, next, -1)
        return expr(ref m, ref mut g, a, "Read", -1, cast)
    }
    if k == "CString" { return emit(ref mut g, "CString", i, next, -1) }
    if k == "Unary.Star" {
        const load = emit(ref mut g, "RawLoad", i, next, -1)
        return expr(ref m, ref mut g, a, "Read", -1, load)
    }
    if k == "Unary.Move" { return place(ref m, ref mut g, a, "Take", holder, next) }
    if k == "Unary.Ref" { return place(ref m, ref mut g, a, "Shared", holder, next) }
    if k == "Unary.Mut" { return place(ref m, ref mut g, a, "Exclusive", holder, next) }
    var at = next
    var j = n.children.len()
    if k == "Closure" {
        at = emit(ref mut g, "Closure", i, at, -1)
        var pos = m.captures.len()
        while pos > 0 {
            pos -= 1
            const index = m.captures.get(pos)
            const slot = m.nodes.borrow(index)
            if slot.children.get(0) != i { continue }
            var access = "Read"
            if slot.mode == "ref" { access = "Shared" }
            if slot.mode == "mut" { access = "Exclusive" }
            if slot.mode == "" && owned(ref m, m.types.get(index)) { access = "Move" }
            g.push(Op { kind:access; site:index; root:m.targets.get(index); path:List<string>.new(); holder:holder; next:at; other:-1 })
            at = g.len() - 1
        }
        return at
    }
    if k == "Call" {
        const head = m.nodes.borrow(a)
        if head.kind == "Id" && head.text == "c_callback" && kind(ref m, m.targets.get(i)) == "Function" {
            return emit(ref mut g, "Callback", i, next, -1)
        }
        if head.kind == "Id" && head.text == "ptr_offset" && m.targets.get(i) < 0 {
            const offset = emit(ref mut g, "Offset", i, next, -1)
            const index = expr(ref m, ref mut g, child(ref m, i, 2), "Read", -1, offset)
            return expr(ref m, ref mut g, child(ref m, i, 1), "Read", -1, index)
        }
        if m.types.get(i) == "never" { at = -1 }
        const loan = i
        var dest = holder
        var method = ""
        var heap = false
        if kind(ref m, a) == "Field" {
            const field = m.nodes.borrow(child(ref m, a, 1))
            method = field.text.clone()
            const base = child(ref m, a, 0)
            heap = container.heap(m.types.get(base))
            if heap && (method == "set" || method == "push") {
                var root = base
                while kind(ref m, root) == "Field" { root = child(ref m, root, 0) }
                dest = m.targets.get(root)
            }
        }
        -- The call uses every argument even when its result is dead.
        var operation = "Call"
        if kind(ref m, m.targets.get(i)) == "Foreign" { operation = "ForeignCall" }
        if n.mode == "fn" || n.mode == "fnmut" { operation = "Dispatch" }
        g.push(Op { kind:operation; site:i; root:-1; path:List<string>.new(); holder:dest; next:at; other:-1 })
        at = g.len() - 1
        var use = "Take"
        if m.targets.get(i) < 0 {
            const callee = m.nodes.borrow(a)
            if callee.text != "Some" && callee.text != "Ok" && callee.text != "Err" { use = "Read" }
        }
        if (heap && (method == "set" || method == "push")) || (method == "new" && container.heap(m.types.get(i))) { use = "Take" }
        while j > 1 {
            j -= 1
            at = expr(ref m, ref mut g, n.children.get(j), use.clone(), loan, at)
        }
        if n.mode == "fn" || n.mode == "fnmut" {
            var receiver = "Shared"
            if n.mode == "fnmut" { receiver = "Exclusive" }
            return place(ref m, ref mut g, a, receiver, loan, at)
        }
        if kind(ref m, a) == "Field" {
            const base = child(ref m, a, 0)
            var access = "Read"
            const param = child(ref m, m.targets.get(i), 1)
            if param >= 0 {
                const recv = m.nodes.borrow(param)
                if recv.kind == "Parameter" && recv.text == "self" {
                    access = "Take"
                    if m.modes.get(param) == "mut" { access = "Exclusive" }
                    if m.modes.get(param) == "ref" { access = "Shared" }
                }
            }
            if heap {
                if method == "borrow" { access = "Shared" }
                if method == "borrow_mut" || method == "set" || method == "push" || method == "clear" || method == "pop" { access = "Exclusive" }
                if method == "into_inner" { access = "Move" }
            }
            if kind(ref m, base) != "Apply" { at = expr(ref m, ref mut g, base, access, loan, at) }
        }
        return at
    }
    if k == "Try" {
        const failure = emit(ref mut g, "Return", i, -1, -1)
        g.push(Op { kind:"Unwrap"; site:i; root:-1; path:List<string>.new(); holder:holder; next:next; other:failure })
        const branch = g.len() - 1
        return expr(ref m, ref mut g, a, "Take", i, branch)
    }
    if k == "Binary.And" || k == "Binary.Or" {
        const merge = emit(ref mut g, "Logic", i, next, -1)
        const right = expr(ref m, ref mut g, child(ref m, i, 1), "Read", -1, merge)
        var yes = right
        var no = next
        if k == "Binary.Or" { yes = next; no = right }
        const branch = emit(ref mut g, "Branch", i, yes, no)
        return expr(ref m, ref mut g, a, "Read", -1, branch)
    }
    at = emit(ref mut g, "Eval", i, next, -1)
    if k == "Record" {
        const omitted = defaults(ref m, i)
        var remaining = omitted.len()
        while remaining > 0 {
            remaining -= 1
            at = expr(ref m, ref mut g, child(ref m, omitted.get(remaining), 2), "Take", holder, at)
        }
    }
    -- Formatting reads its operands but stores only the rendered bytes.
    var dest = holder
    if k == "Text" { dest = -1 }
    while j > 0 {
        j -= 1
        if k == "Record" && (j == 0 || j % 2 == 1) { continue }
        var use = "Read"
        if k == "Record" || k == "Array" || k == "Tuple" { use = "Take" }
        at = expr(ref m, ref mut g, n.children.get(j), use, dest, at)
    }
    return at
}

-- Conditions mentioning result run after evaluating a return value.
-- Handler returns bypass the normal postcondition continuation.
declare has_result(m:ref semantic.Module, i:int):boolean {
    const n = m.nodes.borrow(i)
    if n.kind == "ResultValue" { return true }
    for j in 0..n.children.len() {
        if has_result(ref m, n.children.get(j)) { return true }
    }
    return false
}
declare conditions(m:ref semantic.Module, g:ref mut List<Op>, contract_id:int, post:boolean, next:int, failure:int):int {
    if contract_id < 0 { return next }
    const n = m.nodes.borrow(contract_id)
    var j = n.children.len() - 1
    var at = next
    while j > 0 {
        j -= 1
        const condition = n.children.get(j)
        if has_result(ref m, condition) != post { continue }
        at = emit(ref mut g, "Contract", condition, at, failure)
        at = expr(ref m, ref mut g, condition, "Read", -1, at)
    }
    return at
}

declare dead(g:ref mut List<Op>, local:int, next:int):int {
    g.push(Op { kind:"Dead"; site:local; root:local; path:List<string>.new(); holder:-1; next:next; other:-1 })
    return g.len() - 1
}
declare stmt(m:ref semantic.Module, g:ref mut List<Op>, i:int, next:int, stop:int, again:int, fn_id:int, contract_id:int, failure:int):int {
    if i < 0 { return next }
    const n = m.nodes.borrow(i)
    const k = n.kind.clone()
    var j = n.children.len()
    const a = child(ref m, i, 0)
    const b = child(ref m, i, 1)
    const last = child(ref m, i, j - 1)
    var at = next
    if k == "Unsafe" { return stmt(ref m, ref mut g, a, next, stop, again, fn_id, contract_id, failure) }
    if k == "Assign" && kind(ref m, a) == "Unary.Star" {
        -- A store reads the pointer binding once. It does not overwrite it.
        const store = emit(ref mut g, "RawStore", i, next, -1)
        const value = expr(ref m, ref mut g, b, "Read", -1, store)
        return expr(ref m, ref mut g, child(ref m, a, 0), "Read", -1, value)
    }
    if k == "Block" {
        var on_break = stop
        var on_continue = again
        -- Prepend exits in declaration order for reverse destruction.
        for pos in 0..j {
            const local = n.children.get(pos)
            if kind(ref m, local) == "Const" || kind(ref m, local) == "Var" {
                at = dead(ref mut g, local, at)
                if stop >= 0 { on_break = dead(ref mut g, local, on_break) }
                if again >= 0 { on_continue = dead(ref mut g, local, on_continue) }
            }
        }
        while j > 0 {
            j -= 1
            at = stmt(ref m, ref mut g, n.children.get(j), at, on_break, on_continue, fn_id, contract_id, failure)
        }
        return at
    }
    if k == "If" {
        const yes = stmt(ref m, ref mut g, b, next, stop, again, fn_id, contract_id, failure)
        const no = stmt(ref m, ref mut g, child(ref m, i, 2), next, stop, again, fn_id, contract_id, failure)
        at = emit(ref mut g, "Branch", i, yes, no)
        return expr(ref m, ref mut g, a, "Read", -1, at)
    }
    if k == "Break" { return emit(ref mut g, "Break", i, stop, -1) }
    if k == "Continue" { return emit(ref mut g, "Continue", i, again, -1) }
    if k == "While" || k == "Loop" || k == "For" {
        const header = emit(ref mut g, "Jump", i, -1, -1)
        var step = header
        if k == "For" {
            var exit = -1
            if n.mode == "inclusive" { exit = next }
            step = emit(ref mut g, "RangeStep", i, header, exit)
        }
        at = stmt(ref m, ref mut g, last, step, next, step, fn_id, contract_id, failure)
        if k != "Loop" { at = emit(ref mut g, "Branch", i, at, next) }
        if k == "While" { at = expr(ref m, ref mut g, a, "Read", -1, at) }
        g.set(header, Op { kind:"Jump"; site:i; root:-1; path:List<string>.new(); holder:-1; next:at; other:-1 })
        if k == "For" {
            const init = emit(ref mut g, "RangeInit", i, header, -1)
            at = expr(ref m, ref mut g, child(ref m, i, 2), "Read", -1, init)
            return expr(ref m, ref mut g, b, "Read", -1, at)
        }
        return header
    }
    if k == "Return" {
        at = emit(ref mut g, "Return", i, -1, -1)
        if contract_id >= 0 && a >= 0 {
            var rejected = failure
            if m.modes.get(fn_id) == "" && owned(ref m, m.types.get(a)) {
                rejected = emit(ref mut g, "DropTemp", a, failure, -1)
            }
            const checks = conditions(ref m, ref mut g, contract_id, true, at, rejected)
            if checks != at { at = emit(ref mut g, "Candidate", a, checks, -1) }
        }
        const function = m.nodes.borrow(fn_id)
        if m.modes.get(fn_id) != "" || (function.kind == "Closure" && function.mode != "") { return expr(ref m, ref mut g, a, "Escape", i, at) }
        return expr(ref m, ref mut g, a, "Take", i, at)
    }
    if k == "Const" || k == "Var" {
        var state = "Init"
        if b < 0 || kind(ref m, last) == "Type" { state = "Reserve" }
        g.push(Op { kind:state; site:i; root:i; path:List<string>.new(); holder:-1; next:next; other:-1 })
        at = g.len() - 1
        if b < 0 || kind(ref m, last) == "Type" { return at }
        at = expr(ref m, ref mut g, last, "Take", i, at)
        if m.modes.get(i) != "" { return emit(ref mut g, "Reset", i, at, -1) }
        return at
    }
    if k == "Expression" {
        const value = kind(ref m, a)
        if value != "Id" && value != "Field" && value != "Index" && m.modes.get(a) == "" && owned(ref m, m.types.get(a)) {
            at = emit(ref mut g, "DropTemp", a, next, -1)
        }
        return expr(ref m, ref mut g, a, "Read", -1, at)
    }
    if k == "Match" {
        at = -1
        while j > 1 {
            j -= 1
            const arm = m.nodes.borrow(n.children.get(j))
            const body = arm.children.get(arm.children.len() - 1)
            -- Only the selected arm acquires payload slots. A qualified
            -- variant has an extra name before its label.
            var offset = 0
            const qualifier = m.nodes.borrow(arm.children.get(0))
            const subject = m.types.get(a)
            const family = container.family(subject.clone())
            if arm.children.len() > 2 && (qualifier.text == subject || (family != "" && qualifier.text == family)) { offset = 1 }
            const label = arm.children.get(offset)
            var binding = -1
            var done = next
            var on_break = stop
            var on_continue = again
            const count = arm.children.len() - 1
            for pos in offset + 1..count {
                const slot = arm.children.get(pos)
                if m.targets.get(slot) != slot { continue }
                if binding < 0 { binding = slot }
                done = dead(ref mut g, slot, done)
                if stop >= 0 { on_break = dead(ref mut g, slot, on_break) }
                if again >= 0 { on_continue = dead(ref mut g, slot, on_continue) }
            }
            var entry = stmt(ref m, ref mut g, body, done, on_break, on_continue, fn_id, contract_id, failure)
            if m.modes.get(a) == "" && owned(ref m, subject.clone()) {
                entry = emit(ref mut g, "DropTemp", a, entry, -1)
            }
            var pos = count
            while pos > offset + 1 {
                pos -= 1
                const slot = arm.children.get(pos)
                if m.targets.get(slot) != slot { continue }
                g.push(Op { kind:"Init"; site:slot; root:slot; path:List<string>.new(); holder:-1; next:entry; other:-1 })
                entry = g.len() - 1
            }
            g.push(Op { kind:"Case"; site:label; root:-1; path:List<string>.new(); holder:binding; next:entry; other:at })
            at = g.len() - 1
        }
        var access = "Take"
        if m.modes.get(a) != "" { access = "Read" }
        return expr(ref m, ref mut g, a, access, i, at)
    }
    if k == "Proof" { return conditions(ref m, ref mut g, i, false, next, failure) }
    var base = a
    while kind(ref m, base) == "Field" || kind(ref m, base) == "Index" { base = child(ref m, base, 0) }
    const holder = m.targets.get(base)
    var write = "Write"
    if k == "Assign" && m.modes.get(b) != "" && m.modes.get(a) != "" {
        write = "Rebind"
    }
    at = place(ref m, ref mut g, a, write, i, next)
    at = expr(ref m, ref mut g, b, "Take", holder, at)
    if holder >= 0 && m.modes.get(b) != "" && base == a { at = emit(ref mut g, "Reset", holder, at, -1) }
    if k != "Assign" { return place(ref m, ref mut g, a, "Read", -1, at) }
    return indices(ref m, ref mut g, a, at)
}

pub declare lower(m:ref semantic.Module):List<Op> {
    var g = List<Op>.new()
    for i in 0..m.nodes.len() {
        const n = m.nodes.borrow(i)
        if n.kind == "Closure" && n.text != "" {
            const body = child(ref m, i, n.children.len() - 1)
            const end = emit(ref mut g, "Return", i, -1, -1)
            var start = end
            if kind(ref m, body) == "Block" {
                start = stmt(ref m, ref mut g, body, end, -1, -1, i, -1, -1)
            } else {
                var action = "Take"
                if n.mode != "" { action = "Escape" }
                start = expr(ref m, ref mut g, body, action, i, end)
            }
            emit(ref mut g, "Entry", i, start, -1)
            continue
        }
        if n.kind != "Function" && n.kind != "Method" && n.kind != "Test" { continue }
        const body = child(ref m, i, n.children.len() - 1)
        if kind(ref m, body) != "Block" { continue }
        const end = emit(ref mut g, "Return", i, -1, -1)
        var contract_id = child(ref m, body, 0)
        var failure = -1
        if kind(ref m, contract_id) == "Proof" {
            const contract = m.nodes.borrow(contract_id)
            const handler = contract.children.get(contract.children.len() - 1)
            failure = stmt(ref m, ref mut g, handler, end, -1, -1, i, -1, -1)
        } else { contract_id = -1 }
        const start = stmt(ref m, ref mut g, body, end, -1, -1, i, contract_id, failure)
        emit(ref mut g, "Entry", i, start, -1)
    }
    return g
}

-- A guarded drop consumes only initialized projections. The guard starts
-- clear, is set by initialization and writes, and is cleared by moves and
-- destruction. Preserve the original PC so all incoming edges run cleanup.
declare guard(g:ref mut List<Op>, pc:int, root:int, projected:boolean) {
    const old = g.get(pc)
    const site = old.site
    var path = List<string>.new()
    if projected { path = old.path.clone() }
    const tail = g.len()
    g.push(old)
    g.set(pc, Op { kind:"DropLive"; site:site; root:root; path:path; holder:-1; next:tail; other:-1 })
}

-- Lowering emits each body backwards, ending at its Entry. Thus visiting
-- initializations backwards and prepending guards gives LIFO exit order.
pub declare cleanup(m:ref semantic.Module, g:ref mut List<Op>) {
    const limit = g.len()
    var first = 0
    for end in 0..limit {
        const entry = g.get(end)
        if entry.kind != "Entry" { continue }
        const function = m.nodes.borrow(entry.site)
        var roots = List<int>.new()
        for j in 0..function.children.len() {
            const id = function.children.get(j)
            if kind(ref m, id) == "Parameter" && m.modes.get(id) == "" && owned(ref m, m.types.get(id)) { roots.push(id) }
        }
        const parameters = roots.len()
        var index = end
        while index > first {
            index -= 1
            const init = g.borrow(index)
            if (init.kind == "Init" || init.kind == "Reserve") && m.modes.get(init.root) == "" && owned(ref m, m.types.get(init.root)) { roots.push(init.root) }
        }
        for pc in first..end {
            const op = g.get(pc)
            if op.kind == "Return" {
                var count = roots.len()
                if op.site == entry.site { count = parameters }
                for j in 0..count { guard(ref mut g, pc, roots.get(j), false) }
            }
            if op.kind == "Dead" {
                for j in parameters..roots.len() {
                    if roots.get(j) == op.root { guard(ref mut g, pc, op.root, false); break }
                }
            }
            if op.kind == "Write" && owned(ref m, m.types.get(op.site)) { guard(ref mut g, pc, op.root, true) }
        }
        first = end + 1
    }
}
