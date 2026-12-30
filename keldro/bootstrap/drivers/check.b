@bake("../semantic/container.b")
@bake("../mir/destruction.b")
@bake("../semantic/ffi.b")
@bake("../mir/mir.b")
@bake("../syntax/parser.b")
@bake("../mir/ownership.b")
@bake("../semantic/semantic.b")
@bake("../syntax/ast.b")
@bake(std.env)
@bake(std.fs)
@bake(std.io)

declare dump_ast(source:ref string) {
    match ast.lower(ref source) {
        case Ok(nodes) {
            for i in 0..nodes.len() {
                const item = nodes.borrow(i)
                io.println("{i} {item.kind} {item.start} {item.end} {item.children.len()}")
            }
        }
        case Err(problem) { io.println("Error {problem.start} {problem.end} {problem.message}") }
    }
}

declare emit(item:ref ast.Node, i:int, ty:string, target:int) {
    io.println("{i} {item.kind} {item.start} {item.end} {target} {ty}")
}

-- The linker needs the original symbol even for renamed imports.
declare dump_foreign(m:ref semantic.Module) {
    for j in 0..m.nodes.len() {
        const decl = m.nodes.borrow(j)
        if decl.kind != "Foreign" { continue }
        const symbol = m.nodes.borrow(decl.children.get(0))
        var fixed = "-"
        var args = ""
        for k in 1..decl.children.len() {
            const id = decl.children.get(k)
            const part = m.nodes.borrow(id)
            if part.kind == "Number" { fixed = part.text.clone() }
            if part.kind == "Parameter" {
                const ty = ffi.display(m.types.get(id))
                if args != "" { args = "{args}," }
                args = "{args}{ty}"
            }
        }
        const output = ffi.display(m.types.get(j))
        io.println("{j} {symbol.text} {fixed} ({args}):{output}")
    }
}

declare dump_cleanup(m:ref semantic.Module, graph:ref List<mir.Op>) {
    for pc in 0..graph.len() {
        const op = graph.borrow(pc)
        if op.path.len() > 0 {
            var path = ""
            var pos = op.path.len()
            while pos > 0 {
                pos -= 1
                const part = op.path.get(pos)
                path = "{path}.{part}"
            }
            io.println("{pc} Projection {path}")
        }
        if op.kind != "DropLive" && op.kind != "DropTemp" { continue }
        const ty = destruction.type_of(ref m, ref op)
        io.println("{pc} {op.kind} {op.root} {ty}")
        const family = container.family(ty.clone())
        if family == "Option" || family == "Result" || family == "fn" || family == "fnmut" { continue }
        var dynamic = false
        for j in 0..m.nodes.len() {
            const node = m.nodes.borrow(j)
            if node.kind == "Enum" && node.text == ty { dynamic = true; break }
        }
        if dynamic { continue }
        const actions = destruction.plan(ref m, ty, "")
        for j in 0..actions.len() {
            const action = actions.borrow(j)
            io.println("{pc} {action.kind} {action.target} {action.name} {action.ty}")
        }
    }
}

declare check_mir(file:ref string):Result<List<mir.Op>,parser.Diagnostic> {
    const m = semantic.check_file(ref file)?
    var graph = mir.lower(ref m)
    match ownership.verify(ref m, ref graph) {
        case Some(e) { return Err(e) }
        case None {
            mir.cleanup(ref m, ref mut graph)
            const option = "KELDRO_CLEANUP"
            match env.get(ref option) {
                case Some(_) { dump_cleanup(ref m, ref graph) }
                case None {}
            }
            return Ok(graph)
        }
    }
}

declare main() {
    const key = "KELDRO_SOURCE"
    match env.get(ref key) {
        case Some(path) {
            const option = "KELDRO_AST_ONLY"
            match env.get(ref option) {
                case Some(_) {
                    match fs.read_to_string(ref path) {
                        case Ok(source) { dump_ast(ref source) }
                        case Err(message) { panic(message) }
                    }
                    return
                }
                case None {}
            }
            const mir_key = "KELDRO_MIR"
            match env.get(ref mir_key) {
                case Some(_) {
                    match check_mir(ref path) {
                        case Err(e) { io.println("Error {e.start} {e.end} {e.message}") }
                        case Ok(graph) {
                            for pc in 0..graph.len() {
                                const op = graph.borrow(pc)
                                io.println("{pc} {op.kind} {op.site} {op.root} {op.holder} {op.next} {op.other}")
                            }
                        }
                    }
                    return
                }
                case None {}
            }
            match semantic.check_file(ref path) {
                case Ok(items) {
                    const key_ffi = "KELDRO_FFI"
                    match env.get(ref key_ffi) {
                        case Some(_) { dump_foreign(ref items); return }
                        case None {}
                    }
                    const key_dispatch = "KELDRO_DISPATCH"
                    match env.get(ref key_dispatch) {
                        case Some(_) {
                            for j in 0..items.dispatch.len() {
                                const t = items.dispatch.borrow(j)
                                const body = items.nodes.borrow(t.body)
                                io.println("{j} {t.signature} {t.body} {body.kind} {body.start} {body.end}")
                            }
                            return
                        }
                        case None {}
                    }
                    for i in 0..items.nodes.len() {
                        const item = items.nodes.borrow(i)
                        emit(ref item, i, items.types.get(i), items.targets.get(i))
                    }
                }
                case Err(problem) { io.println("Error {problem.start} {problem.end} {problem.message}") }
            }
        }
        case None { panic("set KELDRO_SOURCE to a source path") }
    }
}
