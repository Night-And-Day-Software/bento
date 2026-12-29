@bake(std.io)
declare divide(a:number, b:number):number {
    proof {
        b != 0
    } incorrect {
        return 0
    }
    return a / b
}

declare addition(a:int, b:int):int {
    proof {
        result == a + b
    } incorrect {
        panic("Addition contract failed")
    }
    return a + b
}

declare main() {
    io.println(divide(9, 2))
    io.println(divide(9, 0))
    io.println(addition(10, 20))
}
