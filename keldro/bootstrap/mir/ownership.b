@bake("../semantic/container.b")
@bake(lifetime)
@bake(mir)
@bake("../semantic/semantic.b")
@bake("../syntax/parser.b")

-- Paths are stored leaf first. A dynamic index overlaps every element,
-- but writing one unknown element cannot restore any specific element.
declare overlaps(a:ref mir.Op, b:ref mir.Op):boolean {
    if a.root != b.root { return false }
    var i = a.path.len()
    var j = b.path.len()
    while i > 0 && j > 0 {
        i -= 1
        j -= 1
        const x = a.path.get(i)
        const y = b.path.get(j)
        if x != y && x != "*" && y != "*" { return false }
    }
    return true
}
declare loan(op:ref mir.Op):boolean {
    return op.kind == "Shared" || op.kind == "Exclusive"
}
declare flags(size:int):List<boolean> {
    var bits = List<boolean>.new()
    for i in 0..size { bits.push(false) }
    return bits
}
declare enqueue(queue:ref mut List<int>, op:ref mir.Op) {
    if op.next >= 0 { queue.push(op.next) }
    if op.other >= 0 { queue.push(op.other) }
}
declare problem(m:ref semantic.Module, i:int, message:string):parser.Diagnostic {
    const n = m.nodes.borrow(i)
    if n.file != "" { return parser.Diagnostic { start:n.start; end:n.end; message:"{n.file}: {message}" } }
    return parser.Diagnostic { start:n.start; end:n.end; message:message }
}
declare moved(g:ref List<mir.Op>, origin:ref mir.Op):int {
    var seen = flags(g.len())
    var queue = List<int>.new()
    enqueue(ref mut queue, ref origin)
    var pos = 0
    while pos < queue.len() {
        const pc = queue.get(pos)
        pos += 1
        if seen.get(pc) { continue }
        seen.set(pc, true)
        const op = g.borrow(pc)
        if overlaps(ref origin, ref op) {
            if op.kind == "Dead" || op.kind == "Init" || op.kind == "Reserve" { continue }
            if op.kind != "Write" { return op.site }
            var restored = op.path.len() <= origin.path.len()
            for i in 0..op.path.len() { if op.path.get(i) == "*" { restored = false } }
            if restored { continue }
        }
        enqueue(ref mut queue, ref op)
    }
    return -1
}

-- Follow a loan until its holder is killed. A conflicting access matters
-- only on paths where the reference is subsequently used. Keep separate
-- visited sets before and after a conflict so joins and cycles converge.
struct State {
    pub pc:int
    pub holder:int
    pub conflict:int
    pub path:string
    pub site:int
}
declare transfer(m:ref semantic.Module, q:ref mut List<State>, op:ref mir.Op, leaf:string) {
    if op.holder < 0 { return }
    const path = lifetime.destination(ref m, op.site, op.holder, leaf)
    q.push(State { pc:op.next; holder:op.holder; conflict:-1; path:path; site:op.site })
}
declare borrowed(m:ref semantic.Module, g:ref List<mir.Op>, origin:ref mir.Op, leaves:ref List<lifetime.Leaf>, seed:int):Option<parser.Diagnostic> {
    var queue = List<State>.new()
    if seed >= 0 {
        const input = leaves.borrow(seed)
        queue.push(State { pc:origin.next; holder:input.slot; conflict:-1; path:input.path.clone(); site:input.slot })
    } else { transfer(ref m, ref mut queue, ref origin, "") }
    var pos = 0
    while pos < queue.len() {
        const state = queue.get(pos)
        var known = false
        for j in 0..pos {
            const prior = queue.borrow(j)
            if prior.pc == state.pc && prior.holder == state.holder && prior.path == state.path && prior.site == state.site && (prior.conflict < 0) == (state.conflict < 0) { known = true; break }
        }
        pos += 1
        if known || state.pc < 0 { continue }
        const op = g.borrow(state.pc)
        const h = state.holder
        var bad = state.conflict
        if op.kind == "Reset" && op.site == h { continue }
        if op.kind == "Dead" && op.root == h { continue }
        -- A payload follows only the arm selected by its variant tag.
        if op.kind == "Case" && lifetime.inside(ref m, h, op.site) {
            const label = m.nodes.borrow(op.site)
            const tag = ".{label.text}"
            if state.path == "" {
                -- A loan on the entire enum can reach any payload.
                if bad >= 0 { return Some(problem(ref m, bad, "conflicting borrow")) }
                transfer(ref m, ref mut queue, ref op, "")
                if op.other >= 0 { queue.push(State { pc:op.other; holder:h; conflict:bad; path:""; site:state.site }) }
                continue
            }
            if lifetime.prefix(state.path.clone(), tag.clone()) {
                if bad >= 0 { return Some(problem(ref m, bad, "conflicting borrow")) }
                if op.holder >= 0 {
                    const rest = lifetime.strip(state.path.clone(), tag)
                    queue.push(State { pc:op.next; holder:op.holder; conflict:-1; path:rest; site:op.holder })
                }
            } else {
                if op.other >= 0 { queue.push(State { pc:op.other; holder:h; conflict:bad; path:state.path.clone(); site:state.site }) }
            }
            continue
        }
        if op.kind == "Unwrap" && op.site == h {
            if bad >= 0 { return Some(problem(ref m, bad, "conflicting borrow")) }
            if lifetime.prefix(state.path.clone(), ".Err") {
                queue.push(State { pc:op.other; holder:h; conflict:-1; path:state.path.clone(); site:state.site })
            } else {
                var tag = ".Ok"
                if lifetime.prefix(state.path.clone(), ".Some") { tag = ".Some" }
                const rest = lifetime.strip(state.path.clone(), tag)
                transfer(ref m, ref mut queue, ref op, rest)
            }
            continue
        }
        if (op.kind == "Call" || op.kind == "ForeignCall" || op.kind == "Dispatch") && op.site == h {
            if bad >= 0 { return Some(problem(ref m, bad, "conflicting borrow")) }
            if op.holder >= 0 {
                const paths = lifetime.outputs(ref m, ref leaves, h, state.site, state.path.clone())
                for j in 0..paths.len() { transfer(ref m, ref mut queue, ref op, paths.get(j)) }
            }
            continue
        }
        if op.kind == "Return" && op.site == h {
            if seed < 0 {
                if m.modes.get(origin.root) == "" && m.modes.get(origin.site) == "" { return Some(problem(ref m, origin.site, "escaping local reference")) }
            } else {
                const input = leaves.borrow(seed)
                for j in 0..leaves.len() {
                    const output = leaves.borrow(j)
                    if output.slot < 0 && output.owner == input.owner && output.path == state.path && !lifetime.compatible(ref m, ref input, ref output) {
                        return Some(problem(ref m, state.site, "result violates input lifetime"))
                    }
                }
            }
            continue
        }
        if op.root == h && op.kind != "Init" && op.kind != "Reserve" {
            -- A destructive replacement does not read the old payload.
            -- A loan previously extracted from it has its own holder.
            if op.kind == "Exclusive" && op.holder >= 0 {
                const call = m.nodes.borrow(op.holder)
                if call.kind == "Call" {
                    const callee = m.nodes.borrow(call.children.get(0))
                    if callee.kind == "Field" && callee.children.get(0) == op.site {
                        const method = m.nodes.borrow(callee.children.get(1))
                        const family = container.family(m.types.get(op.site))
                        if (family == "List" && method.text == "clear") || (family == "Box" && method.text == "set") { continue }
                    }
                }
            }
            var access = ""
            for j in 0..op.path.len() {
                const field = op.path.get(j)
                access = ".{field}{access}"
            }
            const covers = lifetime.prefix(state.path.clone(), access.clone())
            if (op.kind == "Write" || op.kind == "Rebind") && covers && m.modes.get(h) == "" {
                const lhs = m.nodes.borrow(op.site)
                const indexed = lhs.kind == "Index" && container.heap(m.types.get(lhs.children.get(0)))
                if !indexed && !lifetime.inside(ref m, op.holder, state.site) { continue }
            }
            if covers || lifetime.prefix(access.clone(), state.path.clone()) {
                if bad >= 0 { return Some(problem(ref m, bad, "conflicting borrow")) }
                var carries = state.path != "" || m.modes.get(h) == ""
                if op.holder >= 0 {
                    const dest = m.nodes.borrow(op.holder)
                    if dest.kind == "Call" || dest.kind == "Match" || container.heap(m.types.get(op.holder)) || m.modes.get(op.holder) != "" { carries = true }
                }
                -- Reading a copyable scalar field out of a borrowed record
                -- copies the value without carrying the receiver loan.
                if op.kind == "Read" && m.modes.get(op.site) == "" {
                    const ty = m.types.get(op.site)
                    if semantic.numeric(ref ty) || ty == "boolean" || ty == "char" { carries = false }
                }
                if loan(ref op) || op.kind == "Escape" || op.kind == "Move" || (op.kind == "Read" && carries) {
                    var rest = lifetime.strip(state.path.clone(), access)
                    const site = m.nodes.borrow(op.site)
                    if site.kind == "Index" && container.heap(m.types.get(site.children.get(0))) {
                        rest = lifetime.strip(rest.clone(), ".item")
                    }
                    transfer(ref m, ref mut queue, ref op, rest)
                }
                if op.kind == "Move" && covers { continue }
            }
        }
        if seed < 0 && overlaps(ref origin, ref op) && bad < 0 {
            if origin.kind == "Exclusive" || (op.kind != "Read" && op.kind != "Shared") { bad = op.site }
        }
        if op.next >= 0 { queue.push(State { pc:op.next; holder:h; conflict:bad; path:state.path.clone(); site:state.site }) }
        if op.other >= 0 { queue.push(State { pc:op.other; holder:h; conflict:bad; path:state.path.clone(); site:state.site }) }
    }
    return None
}

pub declare verify(m:ref semantic.Module, g:ref List<mir.Op>):Option<parser.Diagnostic> {
    match lifetime.signatures(ref m) {
        case Err(e) { return Some(e) }
        case Ok(leaves) { return analyze(ref m, ref g, ref leaves) }
    }
}
declare analyze(m:ref semantic.Module, g:ref List<mir.Op>, leaves:ref List<lifetime.Leaf>):Option<parser.Diagnostic> {
    var seen = flags(g.len())
    var queue = List<int>.new()
    for i in 0..g.len() {
        const entry = g.borrow(i)
        if entry.kind == "Entry" {
            queue.push(i)
            for j in 0..leaves.len() {
                const input = leaves.borrow(j)
                if input.owner != entry.site || input.slot < 0 { continue }
                match borrowed(ref m, ref g, ref entry, ref leaves, j) {
                    case Some(e) { return Some(e) }
                    case None {}
                }
            }
        }
    }
    var pos = 0
    while pos < queue.len() {
        const pc = queue.get(pos)
        pos += 1
        if seen.get(pc) { continue }
        seen.set(pc, true)
        const op = g.borrow(pc)
        if op.kind == "Move" {
            var projection = op.site
            for depth in 0..op.path.len() {
                const node = m.nodes.borrow(projection)
                if node.kind != "Field" && node.kind != "Index" { break }
                projection = node.children.get(0)
                if mir.destructor(ref m, m.types.get(projection)) >= 0 {
                    return Some(problem(ref m, op.site, "partial move from class with destructor"))
                }
            }
            if m.modes.get(op.root) != "" { return Some(problem(ref m, op.site, "cannot move through a reference")) }
            for j in 0..op.path.len() {
                if op.path.get(j) == "*" { return Some(problem(ref m, op.site, "cannot move through a runtime index")) }
            }
            const bad = moved(ref g, ref op)
            if bad >= 0 { return Some(problem(ref m, bad, "use of moved value")) }
        }
        if loan(ref op) {
            match borrowed(ref m, ref g, ref op, ref leaves, -1) {
                case Some(e) { return Some(e) }
                case None {}
            }
        }
        enqueue(ref mut queue, ref op)
    }
    return None
}

pub declare check(source:ref string):Result<List<mir.Op>,parser.Diagnostic> {
    match semantic.check(ref source) {
        case Err(e) { return Err(e) }
        case Ok(m) {
            var graph = mir.lower(ref m)
            match verify(ref m, ref graph) {
                case Some(e) { return Err(e) }
                case None { mir.cleanup(ref m, ref mut graph); return Ok(graph) }
            }
        }
    }
}
