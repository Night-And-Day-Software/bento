@bake(std.io)
struct Pair { pub label:string; pub n:int }
declare main() {
    var xs = List<Pair>.new()
    for i in 0..9 { xs.push(Pair { label:"item {i}"; n:i }) }
    const saved = xs.get(2)
    xs.set(2, Pair { label:"new"; n:12 })
    io.println(saved.label)
    const item = xs.borrow_mut(2)
    item.n += 1
    io.println(item.n)
    match xs.pop() { case Some(last) { io.println(last.label) }; case None {} }
    xs.clear()
    var pair = Box.new(Pair { label:"boxed"; n:1 })
    const value = pair.into_inner()
    io.println(value.label)
}
