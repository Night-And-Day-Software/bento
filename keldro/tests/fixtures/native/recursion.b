@bake(std.io)
declare fib(n:int):int {
    if n < 2 { return n }
    return fib(n - 1) + fib(n - 2)
}
declare main() {
    io.println(fib(10))
    io.println(-9000000000000000000)
}
