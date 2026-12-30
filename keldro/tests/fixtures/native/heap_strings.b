@bake(std.io)
declare main() {
    var names:List<string> = ["one", "two"]
    const copy = names[0]
    names[0] = "three"
    io.println(copy)
    io.println(names[0])
    const other = names.get(1)
    names.set(1, "four")
    io.println(other)
    names.clear()
    names.push("five")
    io.println(names.get(0))
    var box = Box.new("six")
    box.set("seven")
    const text = box.into_inner()
    io.println(text)
}
