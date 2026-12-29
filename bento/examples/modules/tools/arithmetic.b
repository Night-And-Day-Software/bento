@bake(std.compile)

declare pub add(a:int,b:int):int { return a + b }
declare pub test(a:int):int { 
    proof {
        a == 42
    } incorrect {
        compile.prevent()
    }
    return a
}