@bake(std.io)
@bake(std.fmt)
declare main() {
    const s = 1
    io.println("{s:04X}")
    const min:i128 = -170141183460469231731687303715884105728
    io.println(fmt.format("{{}} {} {:04} {:3} {:.1e}", min, -7, '界', 1.25))
}
