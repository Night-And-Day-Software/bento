@bake(std.io)
declare type Point { a:int; b:int }
declare main() {
    for i in 9223372036854775806..=9223372036854775807 { io.println(i) }
    var p = Point { b:25; a:10 }
    p.a += p.b
    io.println(p.a)
    const pair = (1, 2)
    io.println(pair.1)
    const x = [4, 5]
    io.println(x[0])
}
