@bake(std.io)

declare main() {
    var value = Box.new("Keldro")
    io.println(value.get())
    value.set("hello")
    io.println(value.into_inner())

    var numbers:List<int> = [1, 2, 3]
    numbers.push(4)
    const first = numbers.borrow_mut(0)
    first += 10
    io.println(numbers.get(0))
    match numbers.pop() {
        case Some(last) { io.println(last) }
        case None {}
    }
    io.println(numbers.len())
}
