@bake(std.io)

declare inspect(value:ref string) {
    io.println(value)
}

declare increment(value:ref mut int) {
    value += 1
}

declare main() {
    const message = string.new("Hello")
    inspect(ref message)
    io.println(message)
    var count = 10
    increment(ref mut count)
    io.println(count)

    const copy = message.clone()
    const second = move message
    io.println(copy)
    io.println(second)
}
