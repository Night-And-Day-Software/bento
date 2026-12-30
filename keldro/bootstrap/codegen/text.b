@bake(std.bytes)

-- The parser already checked the spelling and identified expression spans.
pub declare decode(raw:ref List<u8>, start:int, end:int):Result<string,string> {
    var out = List<u8>.new()
    var i = start
    while i < end {
        var c = raw.get(i)
        i += 1
        if c == 92 {
            if i == end { return Err("incomplete escape") }
            c = raw.get(i)
            i += 1
            if c == 110 { c = 10 }
            if c == 114 { c = 13 }
            if c == 116 { c = 9 }
        } else {
            if (c == 123 || c == 125) && i < end && raw.get(i) == c { i += 1 }
        }
        out.push(c)
    }
    return bytes.to_utf8(ref out)
}

-- Write backwards in a caller-owned 32-byte buffer, returning the first digit.
pub declare decimal():string {
    return "function %decimal(i64, i64, i64) -> i64 {{\nblock0(v0: i64, v1: i64, v2: i64):\n v3 = icmp_imm slt v0, 0\n v4 = ireduce.i8 v1\n v5 = band v3, v4\n v6 = ineg v0\n v7 = select v5, v6, v0\n v8 = iadd_imm v2, 31\n v9 = iconst.i8 0\n store v9, v8\n v10 = iconst.i64 10\n jump block1(v7, v8)\nblock1(v11: i64, v12: i64):\n v13 = urem v11, v10\n v14 = ireduce.i8 v13\n v15 = iadd_imm v14, 48\n v16 = iadd_imm v12, -1\n store v15, v16\n v17 = udiv v11, v10\n brif v17, block1(v17, v16), block2\nblock2:\n brif v5, block3, block4\nblock3:\n v18 = iadd_imm v16, -1\n v19 = iconst.i8 45\n store v19, v18\n return v18\nblock4:\n return v16\n}}"
}
