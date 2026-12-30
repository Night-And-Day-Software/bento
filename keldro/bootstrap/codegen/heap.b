-- A descriptor stores data, initialized count and capacity in words.
-- Grow geometrically, rejecting overflow before modifying the owner.
pub declare append():string {
    var ir = "function %append(i64, i64) -> i64 {{\n sig0 = (i64, i64) -> i64\n fn0 = u0:16 sig0\nblock0(v0: i64, v1: i64):\n v2 = load.i64 v0"
    ir = "{ir}\n v3 = load.i64 v0+8\n v4 = load.i64 v0+16\n v5 = icmp ult v3, v4\n brif v5, block2(v2), block1\nblock1:"
    ir = "{ir}\n v6 = iconst.i64 4\n v7 = ishl_imm v4, 1\n v8 = select v4, v7, v6\n v9 = iconst.i64 8\n v10, v11 = umul_overflow v8, v9"
    ir = "{ir}\n trapnz v11, int_ovf\n v12 = call fn0(v2, v10)\n trapz v12, user1\n store v12, v0\n store v8, v0+16"
    ir = "{ir}\n jump block2(v12)\nblock2(v13: i64):\n v14 = imul_imm v3, 8\n v15 = iadd v13, v14\n store v1, v15"
    ir = "{ir}\n v16 = iadd_imm v3, 1\n store v16, v0+8\n return v15\n}}"
    return ir
}
pub declare element():string {
    var ir = "function %element(i64, i64) -> i64 {{\n sig0 = ()\n fn0 = u0:11 sig0\nblock0(v0: i64, v1: i64):\n v2 = load.i64 v0+8"
    ir = "{ir}\n v3 = icmp ult v1, v2\n brif v3, block1, block2\nblock1:\n v4 = load.i64 v0\n v5 = imul_imm v1, 8"
    ir = "{ir}\n v6 = iadd v4, v5\n return v6\nblock2:\n call fn0()\n trap user2"
    ir = "{ir}\n}}"
    return ir
}
pub declare clear():string {
    var ir = "function %clear(i64, i64) {{\n sig0 = (i64)\n fn0 = u0:4 sig0\nblock0(v0: i64, v1: i64):\n v2 = load.i64 v0"
    ir = "{ir}\n v3 = load.i64 v0+8\n v4 = iconst.i64 0\n store v4, v0+8\n brif v1, block1(v3), block3\nblock1(v5: i64):"
    ir = "{ir}\n brif v5, block2, block3\nblock2:\n v6 = iadd_imm v5, -1\n v7 = imul_imm v6, 8\n v8 = iadd v2, v7"
    ir = "{ir}\n v9 = load.i64 v8\n call fn0(v9)\n jump block1(v6)\nblock3:\n return"
    ir = "{ir}\n}}"
    return ir
}
