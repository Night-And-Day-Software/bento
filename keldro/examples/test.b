@bake(std.io)
@bake(std.compile)

declare thisFunctionShouldReturn42(a:number):number {
    proof {
        a == 42
    } incorrect {
        compile.prevent()
    }

    return 42
}

declare main() {
    io.println(thisFunctionShouldReturn42(42))
    io.println(thisFunctionShouldReturn42(24)) -- this should fail and prevent compilation
}