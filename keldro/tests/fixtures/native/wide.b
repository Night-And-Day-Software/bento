@bake(std.io)
declare main() {
    var bound:u128 = 1
    for i in 0..127 { bound *= 2 }
    const max:u128 = 340282366920938463463374607431768211455
    io.println(bound < max)
    io.println((bound >> 64) as u64)
    const n:u8 = 9
    const value = (n as u128) * 10 + 5
    io.println(value as int)
}
