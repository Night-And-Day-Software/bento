@bake(std.io)
declare main() {
    const text = string.new("first")
    var replace:fn mut(string):string = (next:string):string => {
        const old = text.clone()
        text = next
        return old
    }
    io.println(replace("second"))
    var moved = replace
    io.println(moved("third"))
}
