@bake(std.io)
declare main() {
    var items = List<int>.new()
    for i in 0..20 { items.push(i) }
    io.println(items.len())
    items.set(2, 12)
    io.println(items.get(2))
    const x = items.borrow_mut(3)
    x += 2
    io.println(items[3])
    items[4] = 110
    io.println(items.get(4))
    items.clear()
    io.println(items.is_empty())
    items.push(35)
    io.println(items.get(0))
    var b = Box.new(7)
    b.set(8)
    io.println(b.get())
    io.println(b.into_inner())
}
