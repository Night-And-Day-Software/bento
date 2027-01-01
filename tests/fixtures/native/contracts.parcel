@bake(std.io)
declare checked(x:int):int {
    proof {
        x != 0 && 100 / x > 0
        result < 20
    } incorrect { return -1 }
    if x == 1 { return 21 }
    return x + 5
}
declare name(ok:boolean):string {
    proof { result != "bad" } incorrect { return "fallback" }
    if ok { return "good" }
    return "bad"
}
declare main() {
    io.println(checked(0))
    io.println(checked(1))
    io.println(checked(3))
    io.println(name(false))
    io.println(name(true))
}
