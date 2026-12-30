@bake(std.io)

declare first(available:boolean):Option<int> {
    if available { return Some(21) }
    return none
}
declare twice(available:boolean):Option<int> {
    return Some(first(available)? * 2)
}
declare read_name(available:boolean):Result<string,string> {
    if available { return Ok("Keldro") }
    return Err("missing name")
}
declare greet(available:boolean):Result<int,string> {
    const name = read_name(available)?
    io.println(name)
    return Ok(1)
}
declare main() {
    match twice(true) {
        case Some(value) { io.println(value) }
        case None { io.println("empty") }
    }
    match twice(false) {
        case Some(value) { io.println(value) }
        case None { io.println("empty") }
    }
    match greet(true) {
        case Ok(count) { io.println(count) }
        case Err(message) { io.println(message) }
    }
    match greet(false) {
        case Ok(count) { io.println(count) }
        case Err(message) { io.println(message) }
    }
}
