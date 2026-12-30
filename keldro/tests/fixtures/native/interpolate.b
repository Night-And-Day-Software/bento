@bake(std.io)
declare main() {
    const name = "世界"
    const low = -9223372036854775807 - 1
    const high:u64 = 18446744073709551615
    io.println("{{{name}}} {low} {high} {true} {2 + 3}")
    io.println("a\tb\nc\\d\"e\{f\}")
    io.println("{name.clone()}{name}")
}
