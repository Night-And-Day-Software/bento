@bake(std.io)
declare change(flag:boolean, count:int) {
    var x = 1
    var y = 2
    var r = ref mut x
    if flag { r = ref mut y }
    for i in 0..count {
        r += 10
        r = ref mut x
    }
    r += 1
    io.println(x)
    io.println(y)
}
declare main() {
    change(false,0)
    change(true,0)
    change(true,2)
}
