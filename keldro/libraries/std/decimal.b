-- Exact decimal conversion for the bootstrap f32/f64 formatting rules.
-- Digits are little-endian. A negative binary exponent -k is represented
-- by multiplying by 5^k and moving the decimal point k places left.
declare scale_digits(buf: ptr<mut u8>, count: int, factor: u64) -> int {
    unsafe {
        var carry: u64 = 0
        var i = 0
        while i < count {
            const cell = ptr_offset(buf, i as usize)
            const total = *cell as u64 * factor + carry
            *cell = (total % 10) as u8
            carry = total / 10
            i += 1
        }
        while carry != 0 {
            *ptr_offset(buf, i as usize) = (carry % 10) as u8
            i += 1
            carry /= 10
        }
        return i
    }
}

declare decimal_digits(buf: ptr<mut u8>, value: f64) -> (int, int) {
    if value == 0.0 {
        unsafe { *buf = 0 }
        return (1, 1)
    }
    var fraction = value
    var exponent = 0
    while fraction >= 9007199254740992.0 {
        fraction /= 2.0
        exponent += 1
    }
    while fraction < 4503599627370496.0 {
        fraction *= 2.0
        exponent -= 1
    }
    var mantissa = fraction as u64
    while exponent < 0 && (mantissa & 1) == 0 {
        mantissa = mantissa >> 1
        exponent += 1
    }
    var n = 0
    while mantissa != 0 {
        unsafe { *ptr_offset(buf, n as usize) = (mantissa % 10) as u8 }
        mantissa /= 10
        n += 1
    }
    var shift = 0
    if exponent < 0 { shift = exponent }
    -- Work in batches so tiny subnormals need at most 90 large multiplies.
    while exponent <= -12 {
        n = scale_digits(buf, n, 244140625)
        exponent += 12
    }
    while exponent >= 29 {
        n = scale_digits(buf, n, 536870912)
        exponent -= 29
    }
    while exponent < 0 {
        n = scale_digits(buf, n, 5)
        exponent += 1
    }
    while exponent > 0 {
        n = scale_digits(buf, n, 2)
        exponent -= 1
    }
    return (n, n + shift)
}

declare digit_at(buf: ptr<mut u8>, index: int) -> u8 {
    unsafe { return *ptr_offset(buf, index as usize) }
}

-- Round once, with exact halfway cases going to the even last digit.
declare round_digits(buf: ptr<mut u8>, count: int, point: int, keep: int) -> (int, int) {
    if keep >= count { return (count, point) }
    if keep < 0 {
        unsafe { *buf = 0 }
        return (1, 1)
    }
    const cut = count - keep
    const first = digit_at(buf, cut - 1)
    var up = first > 5
    if first == 5 {
        up = keep > 0 && (digit_at(buf, cut) & 1) != 0
        var j = 0
        while j < cut - 1 && !up {
            up = digit_at(buf, j) != 0
            j += 1
        }
    }
    var i = 0
    unsafe {
        while i < cut {
            *ptr_offset(buf, i as usize) = 0
            i += 1
        }
        if up {
            while i < count && digit_at(buf, i) == 9 {
                *ptr_offset(buf, i as usize) = 0
                i += 1
            }
            if i == count {
                *buf = 1
                return (1, point + 1)
            }
            *ptr_offset(buf, i as usize) = digit_at(buf, i) + 1
        } else {
            if keep == 0 { return (1, 1) }
        }
    }
    return (count, point)
}

declare ascii_digit(buf: ptr<mut u8>, n: int, position: int) -> u8 {
    if position < 0 || position >= n { return 48 }
    return 48 + digit_at(buf, n - position - 1)
}

declare write_decimal(dst: ptr<mut u8>, buf: ptr<mut u8>, value: f64, style: u64, precision: int) {
    const exact = decimal_digits(buf, value)
    var keep = precision + 1
    if style == 102 { keep = exact.1 + precision }
    if style == 0 {
        keep = precision
        if keep == 0 { keep = 1 }
    }
    const rounded = round_digits(buf, exact.0, exact.1, keep)
    const n = rounded.0
    var point = rounded.1
    var places = precision
    var scientific = style == 101 || style == 69
    if style == 0 {
        scientific = point <= -4 || point > keep
        var zeros = 0
        while zeros < n - 1 && digit_at(buf, zeros) == 0 { zeros += 1 }
        places = n - zeros - point
        if scientific { places = n - zeros - 1 }
    }
    var power = point - 1
    if scientific { point = 1 }
    unsafe {
        var i: usize = 0
        if point <= 0 {
            *dst = 48
            i = 1
        }
        var j = 0
        while j < point {
            *ptr_offset(dst, i) = ascii_digit(buf, n, j)
            i += 1
            j += 1
        }
        if places > 0 {
            *ptr_offset(dst, i) = 46
            i += 1
            j = 0
            while j < places {
                *ptr_offset(dst, i) = ascii_digit(buf, n, point + j)
                i += 1
                j += 1
            }
        }
        if scientific {
            *ptr_offset(dst, i) = 101
            if style == 69 { *ptr_offset(dst, i) = 69 }
            i += 1
            *ptr_offset(dst, i) = 43
            if power < 0 {
                *ptr_offset(dst, i) = 45
                power = -power
            }
            i += 1
            if power >= 100 {
                *ptr_offset(dst, i) = (48 + power / 100) as u8
                i += 1
            }
            *ptr_offset(dst, i) = (48 + power / 10 % 10) as u8
            *ptr_offset(dst, i + 1) = (48 + power % 10) as u8
            i += 2
        }
        *ptr_offset(dst, i) = 0
    }
}

declare format_float(value: f64, style: u64, precision: int, width: int) -> ptr<mut u8> {
    unsafe {
        -- 309 integer digits, a point, up to 64 decimals, sign and terminator.
        -- The exact expansion has at most 768 digits before rounding.
        const temp = allocate(1200)
        var dst = temp
        var x = value
        if x < 0.0 || (x == 0.0 && 1.0 / x < 0.0) {
            *temp = 45
            dst = ptr_offset(temp, 1)
            x = -x
        }
        if x != x {
            if style == 69 { memcpy(dst, c"NAN", 4) } else { memcpy(dst, c"nan", 4) }
        } else {
            if x > 0.0 && x == x / 2.0 {
                if style == 69 { memcpy(dst, c"INF", 4) } else { memcpy(dst, c"inf", 4) }
            } else {
                write_decimal(dst, ptr_offset(temp, 400), x, style, precision)
            }
        }
        const output = padded(temp as cstr, width)
        free(temp)
        return output
    }
}
