@bake(std.io)
declare type Pair { a:string; b:string }
declare show(stop:boolean) {
    if stop { return }
    var pair = Pair { a:"first"; b:"second" }
    const one = pair.a
    pair.a = "replacement"
    io.println(one)
    io.println(pair.b)
    io.println(pair.a)
}
declare main() {
    show(true)
    show(false)
    for i in 0..5 {
        if i == 1 { continue }
        if i == 4 { break }
        io.println(i)
    }
}
