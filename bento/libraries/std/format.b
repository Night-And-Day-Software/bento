declare padded(text: cstr, width: int) -> ptr<mut u8> {
    unsafe {
        const length = strlen(text)
        var columns: int = 0
        var i: usize = 0
        while i < length {
            if (*ptr_offset(text, i) & 192) != 128 { columns += 1 }
            i += 1
        }
        var requested = width
        var fill: u8 = 32
        var sign: usize = 0
        if width < 0 {
            requested = -width
            fill = 48
            if *text == 45 { sign = 1 }
        }
        var pad: usize = 0
        if requested > columns { pad = (requested - columns) as usize }
        const dst = buffer(length + pad)
        if sign != 0 { *dst = 45 }
        i = 0
        while i < pad {
            *ptr_offset(dst, sign + i) = fill
            i += 1
        }
        memcpy(ptr_offset(dst, sign + pad), ptr_offset(text, sign), length - sign)
        return finish(dst)
    }
}

declare format_string(text: cstr, width: int) -> ptr<mut u8> {
    const output = padded(text, width)
    unsafe { drop(text as ptr<mut u8>) }
    return output
}

declare format_bool(value: u64, width: int) -> ptr<mut u8> {
    if value == 0 { return padded(c"false", width) }
    return padded(c"true", width)
}

declare format_char(code: u64, width: int) -> ptr<mut u8> {
    if code == 0 { return padded(c"\\0", width) }
    unsafe {
        const temp = buffer(4)
        const size = encode(code, temp)
        *ptr_offset(temp, size) = 0
        const output = padded(temp as cstr, width)
        free(temp)
        return output
    }
}

declare format_int(value: u128, signed: u64, style: u64, width: int) -> ptr<mut u8> {
    const negative = signed != 0 && (value >> 127) != 0
    var n = value
    if negative { n = ~value + 1 }
    var radix: u128 = 10
    if style == 120 || style == 88 { radix = 16 }
    if style == 111 { radix = 8 }
    if style == 98 { radix = 2 }
    var alpha: u8 = 97
    if style == 88 { alpha = 65 }
    unsafe {
        -- At most 128 binary digits and a sign.
        const temp = buffer(129)
        var i: usize = 129
        loop {
            const digit = (n % radix) as u8
            i -= 1
            if digit < 10 {
                *ptr_offset(temp, i) = 48 + digit
            } else {
                *ptr_offset(temp, i) = alpha + digit - 10
            }
            n /= radix
            if n == 0 { break }
        }
        if negative {
            i -= 1
            *ptr_offset(temp, i) = 45
        }
        const output = padded(ptr_offset(temp, i) as cstr, width)
        free(temp)
        return output
    }
}

declare print_f32(value: f32) { print_float(value as f64, 7) }
declare print_f64(value: f64) { print_float(value, 15) }

declare print_float(value: f64, precision: int) {
    const text = format_float(value, 0, precision, 0)
    unsafe { puts(text as cstr) }
    drop(text)
}
