@bake(std.compile)
@bake(std.io)

declare testProofChecker(a:int):int {
    proof { a != 0 } incorrect { compile.prevent() }
    return a
}

declare main() {
    proof {
        2 + 3 == 5
    } incorrect {
        compile.prevent()
    }
    compile.assert(6 * 7 == 42, "Unexpected product")
    io.println(testProofChecker(5))
    -- This value is checked when the program runs.
    var value = 2
    io.println(testProofChecker(value))
    -- Uncommenting this call stops compilation before anything prints.
    -- io.println(testProofChecker(0))
    io.println("Checks passed")
}
