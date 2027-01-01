@bake(std.io)
declare enum Item {
    Empty
    Named(name:string, count:int)
}
declare get(flag:boolean):Result<int,string> {
    if flag { return Ok(34) }
    return Err("failure")
}
declare wrap(flag:boolean):Result<(int, int),string> {
    const x = get(flag)?
    return Ok((x, x + 1))
}
declare main() {
    const value = Item.Named("count", 35)
    match value {
        case Named(name, count) { io.println(name); io.println(count) }
        case Empty { io.println("empty") }
    }
    const empty = Item.Empty
    match empty { case Empty { io.println("yes") }; case _ {} }
    for i in 0..2 {
        match wrap(i == 1) {
            case Ok(pair) { io.println(pair.1) }
            case Err(message) { io.println(message) }
        }
    }
    const maybe:Option<string> = Some("discard")
    match maybe { case Some(_) {}; case None {} }
}
