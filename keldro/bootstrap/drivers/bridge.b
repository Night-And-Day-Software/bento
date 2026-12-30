@bake("../backend/clif.b")
@bake(std.env)

declare checked(h:int, status:int):int {
    if status < 0 {
        const message = clif.error()
        clif.release(h)
        panic(message)
    }
    return status
}
declare main() {
    const key = "KELDRO_OBJECT"
    match env.get(ref key) {
        case None { panic("set KELDRO_OBJECT") }
        case Some(path) {
            const h = clif.create()
            if h < 0 { panic(clif.error()) }
            const puts = checked(h, clif.symbol(h, "puts", "(i64) -> i32", 1))
            const id = checked(h, clif.symbol(h, "main", "() -> i32", 0))
            const msg = checked(h, clif.data(h, "message", "bridge"))
            const body = "function %main() -> i32 {{\n ss0 = explicit_slot 4\n gv0 = symbol u1:{msg}\n sig0 = (i64) -> i32\n fn0 = u0:{puts} sig0\nblock0:\n v0 = iconst.i32 7\n v1 = imul_imm v0, 5\n stack_store v1, ss0\n v2 = stack_load.i32 ss0\n v3 = global_value.i64 gv0\n v4 = call fn0(v3)\n v5 = icmp_imm eq v2, 35\n brif v5, block1(v2), block2\nblock2:\n jump block1(v0)\nblock1(v6: i32):\n return v6\n}}"
            checked(h, clif.define(h, id, body))
            if clif.emit(h, path) < 0 { panic(clif.error()) }
        }
    }
}
