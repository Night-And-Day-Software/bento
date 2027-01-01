@bake(std.io)
declare twice(x:int):int { return x * 2 }
declare apply(f:fn(int):int, x:int):int { return f(x) }
declare choose(double:boolean, offset:int):fn(int):int {
    if double { return twice }
    const add = (x:int):int => x + offset
    return add
}
declare main() {
    var g = choose(false, 2)
    io.println(g(40))
    g = choose(true, 0)
    io.println(g(3))
    io.println(apply(twice, 21))
}
