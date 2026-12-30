@bake(std.io)
declare main() {
    const a = "hello"
    const b = a.clone()
    if a == b { io.println(1) }
    if a.clone() != "other" { io.println(2) }
}
