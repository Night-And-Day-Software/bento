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

declare main() {
    const key = "BENTO_SOURCE"
    match env.get(ref key) {
        case Some(path) {
            match fs.read_to_string(ref path) {
                case Ok(source) {
                    const option = "BENTO_AST_ONLY"
                    match env.get(ref option) {
                        case Some(_) { dump_ast(ref source); return }
                        case None {}
                    }
                    const mir_key = "BENTO_MIR"
                    match env.get(ref mir_key) {
                        case Some(_) {
                            match ownership.check(ref source) {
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
                    match semantic.check(ref source) {
                        case Ok(items) {
                            for i in 0..items.nodes.len() {
                                const item = items.nodes.borrow(i)
                                emit(ref item, i, items.types.get(i), items.targets.get(i))
                            }
                        }
                        case Err(problem) { io.println("Error {problem.start} {problem.end} {problem.message}") }
                    }
                }
                case Err(message) { panic(message) }
            }
        }
        case None { panic("set BENTO_SOURCE to a source path") }
    }
}
