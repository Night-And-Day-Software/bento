@bake(std.compile)
@bake(std.io)

declare main() {
    proof {
        2 + 3 == 5
    } incorrect {
        compile.prevent()
    }
    compile.assert(6 * 7 == 42, "Unexpected product")
    io.println("Checks passed")
}
