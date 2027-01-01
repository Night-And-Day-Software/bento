@bake(std.io)
declare last(values:ref mut List<string>):Option<string> {
    const message = values.pop()?
    return Some("last {message}")
}
declare main() {
    var values:List<string> = ["first", "second"]
    for i in 0..3 {
        match last(ref mut values) {
            case Some(message) { io.println(message) }
            case None { io.println("empty") }
        }
    }
    const empty:Option<int> = None
    match empty { case Some(value) { io.println(value) }; case None { io.println(0) } }
}
