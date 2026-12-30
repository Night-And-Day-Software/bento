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

declare check_mir(file:ref string):Result<List<mir.Op>,parser.Diagnostic> {
    const m = semantic.check_file(ref file)?
    const graph = mir.lower(ref m)
    match ownership.verify(ref m, ref graph) {
        case Some(e) { return Err(e) }
        case None { return Ok(graph) }
    }
}

declare main() {
    const key = "BENTO_SOURCE"
    match env.get(ref key) {
        case Some(path) {
            const option = "BENTO_AST_ONLY"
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
            const mir_key = "BENTO_MIR"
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
                    const key_dispatch = "BENTO_DISPATCH"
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
        case None { panic("set BENTO_SOURCE to a source path") }
    }
}
