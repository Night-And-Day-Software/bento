@bake(std.io)
declare main() {
    const a:u8 = 129
    io.println(a << 1)
    io.println(~a)
    const n:i16 = -123
    io.println(n >> 2)
    io.println((a ^ 3) & 7)
    io.println(-9223372036854775808)
}
