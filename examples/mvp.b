@bake(std.io)
declare add(a:int, b:int):int {
    return a + b
}
declare main() {
    const x = 10
    var y = 20
    y += 5
    io.println(add(x, y))
}
