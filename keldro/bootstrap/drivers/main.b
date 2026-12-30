@bake("../syntax/lexer.b")
@bake(std.env)
@bake(std.fs)
@bake(std.io)

declare emit(item:ref lexer.Token) {
    io.println("{item.kind} {item.start} {item.end}")
}

declare main() {
    const key = "KELDRO_SOURCE"
    match env.get(ref key) {
        case Some(path) {
            match fs.read_to_string(ref path) {
                case Ok(source) {
                    match lexer.lex(ref source) {
                        case Ok(items) {
                            for i in 0..items.len() {
                                const item = items.borrow(i)
                                emit(ref item)
                            }
                        }
                        case Err(problem) { emit(ref problem) }
                    }
                }
                case Err(message) { panic(message) }
            }
        }
        case None { panic("set KELDRO_SOURCE to a source path") }
    }
}
