@bake(std.io)
declare pass(x:string):string {
    const local = "inner"
    return x
}
declare replace(x:ref mut string) {
    x = "new"
}
declare main() {
    var a = "first"
    const b = "second"
    const c = a.clone()
    a = pass(a)
    replace(ref mut a)
    const moved = b
    pass("discarded")
    io.println(pass("temporary"))
    io.println(c)
    io.println(a)
    io.println(moved)
}
