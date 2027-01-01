@bake(std.bytes)

pub declare halves(digits:ref string):(u64,u64) {
    const raw = bytes.from_utf8(ref digits)
    var value:u128 = 0
    for i in 0..raw.len() { value = value * 10 + (raw.get(i) - 48) as u128 }
    const mask:u128 = 18446744073709551615
    return ((value & mask) as u64, (value >> 64) as u64)
}

-- Only double when another multiplier bit remains. Every addition is checked.
pub declare multiply():string {
    var ir = "function %multiply(i64, i64, i64) {{\nblock0(v0: i64, v1: i64, v2: i64):\n v3 = load.i128 v0\n v4 = load.i128 v1\n v5 = iconst.i64 0\n v6 = uextend.i128 v5\n jump block1(v3, v4, v6)"
    ir = "{ir}\nblock1(v7: i128, v8: i128, v9: i128):\n v10 = ireduce.i64 v8\n v11 = band_imm v10, 1\n v12 = select v11, v7, v6\n v13, v14 = uadd_overflow v9, v12\n trapnz v14, int_ovf"
    ir = "{ir}\n v15 = ushr_imm v8, 1\n v16 = icmp eq v15, v6\n brif v16, block3, block2\nblock2:\n v17, v18 = uadd_overflow v7, v7\n trapnz v18, int_ovf\n jump block1(v17, v15, v13)"
    return "{ir}\nblock3:\n store v13, v2\n return\n}}"
}
