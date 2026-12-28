@bake(std.io)
declare choose():string {
    const outer = "outer"
    for i in 0..4 {
        const item = "item"
        if i < 2 { continue }
        return "out"
    }
    return outer
}
declare main() {
    io.println(choose())
    loop {
        const s = "leave"
        break
    }
    const s = "exit"
    return
}
