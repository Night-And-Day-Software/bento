@bake(std.io)
@bake(std.path)
@bake(std.fs)

declare main() {
    const dir = "examples"
    const name = "mvp.b"
    const source = path.join(ref dir, ref name)
    match fs.read_to_string(ref source) {
        case Ok(text) { io.println(text) }
        case Err(message) { io.println(message) }
    }
}
