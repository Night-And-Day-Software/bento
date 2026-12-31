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

pub struct Spec { pub width:int; pub precision:int; pub style:int }
pub declare spec(raw:ref string):Spec {
    const data = bytes.from_utf8(ref raw)
    var width = 0
    var precision = -1
    var style = 0
    for i in 0..data.len() {
        const c = data.get(i) as int
        if c == 46 { precision = 0; continue }
        if c < 48 || c > 57 { style = c; continue }
        if precision < 0 { width = width * 10 + c - 48 }
        else { precision = precision * 10 + c - 48 }
    }
    if data.len() > 0 && data.get(0) == 48 { width = -width }
    return Spec { width:width; precision:precision; style:style }
}

-- Divide a two-word magnitude by the radix in four 32-bit limbs. Each
-- remainder fits in four bits, so the next dividend always fits in i64.
pub declare radix():string {
    var code = "function %radix(i64,i64,i64,i64,i64,i64) -> i64 {{\nblock0(v0:i64,v1:i64,v2:i64,v3:i64,v4:i64,v5:i64):\n"
    code = "{code} v6 = icmp_imm slt v1, 0\n v7 = ireduce.i8 v2\n v8 = band v6, v7\n v9 = ineg v0\n v10 = icmp_imm ne v0, 0\n v11 = uextend.i64 v10\n v12 = ineg v1\n v13 = isub v12, v11\n v14 = select v8, v9, v0\n v15 = select v8, v13, v1\n"
    code = "{code} v16 = ushr_imm v15, 32\n v17 = band_imm v15, 4294967295\n v18 = ushr_imm v14, 32\n v19 = band_imm v14, 4294967295\n v20 = iadd_imm v5, 135\n v21 = iconst.i8 0\n store v21, v20\n jump block1(v16,v17,v18,v19,v20)\nblock1(v22:i64,v23:i64,v24:i64,v25:i64,v26:i64):\n v27 = iconst.i64 0\n"
    for j in 0..4 {
        const a = 27 + j * 4
        const b = a + 1
        const c = a + 2
        const d = a + 3
        const e = a + 4
        const limb = 22 + j
        code = "{code} v{b} = ishl_imm v{a}, 32\n v{c} = bor v{b}, v{limb}\n v{d} = udiv v{c}, v3\n v{e} = urem v{c}, v3\n"
    }
    code = "{code} v44 = icmp_imm ult v43, 10\n v45 = iadd_imm v43, 48\n v46 = iadd v43, v4\n v47 = select v44, v45, v46\n v48 = iadd_imm v26, -1\n istore8 v47, v48\n v49 = bor v30, v34\n v50 = bor v38, v42\n v51 = bor v49, v50\n brif v51, block1(v30,v34,v38,v42,v48), block2\nblock2:\n brif v8, block3, block4\nblock3:\n v52 = iadd_imm v48, -1\n v53 = iconst.i8 45\n store v53, v52\n return v52\nblock4:\n return v48\n}}"
    return code
}

-- Count Unicode scalars, then write padding before the text or after a
-- leading minus. The caller owns the returned allocation.
pub declare padding():string {
    var code = "function %pad(i64,i64) -> i64 {{\n sig0 = (i64) -> i64\n sig1 = (i64,i64,i64) -> i64\n fn0 = u0:13 sig0\n fn1 = u0:14 sig1\nblock0(v0:i64,v1:i64):\n v2 = iconst.i64 0\n jump block1(v0,v2)\nblock1(v3:i64,v4:i64):\n v5 = uload8.i64 v3\n brif v5, block2, block3\nblock2:\n v6 = band_imm v5, 192\n v7 = icmp_imm ne v6, 128\n v8 = uextend.i64 v7\n v9 = iadd v4, v8\n v10 = iadd_imm v3, 1\n jump block1(v10,v9)\n"
    code = "{code}block3:\n v11 = icmp_imm slt v1, 0\n v12 = ineg v1\n v13 = select v11, v12, v1\n v14 = isub v13, v4\n v15 = smax v14, v2\n v16 = isub v3, v0\n v17 = iadd_imm v16, 1\n v18 = iadd v17, v15\n v19 = call fn0(v18)\n trapz v19, user1\n v20 = uload8.i64 v0\n v21 = icmp_imm eq v20, 45\n v22 = band v11, v21\n v23 = uextend.i64 v22\n istore8 v20, v19\n v24 = iadd v19, v23\n v25 = iconst.i8 48\n v26 = iconst.i8 32\n v27 = select v11, v25, v26\n jump block4(v24,v15)\n"
    return "{code}block4(v28:i64,v29:i64):\n brif v29, block5, block6\nblock5:\n store v27, v28\n v30 = iadd_imm v28, 1\n v31 = iadd_imm v29, -1\n jump block4(v30,v31)\nblock6:\n v32 = iadd v0, v23\n v33 = isub v17, v23\n v34 = call fn1(v28,v32,v33)\n return v19\n}}"
}
