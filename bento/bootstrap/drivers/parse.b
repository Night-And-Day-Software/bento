@bake("../syntax/parser.b")
@bake(std.env)
@bake(std.fs)
@bake(std.io)

declare emit(item:ref parser.Node) {
    io.println("{item.kind} {item.start} {item.end} {item.first}")
}

declare main() {
    const key = "BENTO_SOURCE"
    match env.get(ref key) {
        case Some(path) {
            match fs.read_to_string(ref path) {
                case Ok(source) {
                    match parser.parse(ref source) {
                        case Ok(items) {
                            for i in 0..items.len() {
                                const item = items.borrow(i)
                                emit(ref item)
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
