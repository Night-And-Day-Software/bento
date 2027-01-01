-- Avoid using wide multiplication, division or float casts inside their own
-- implementations. Keep the common single-word division path short.
declare divide(a: u128, b: u128, remainder: boolean) -> u128 {
    if b == 0 { unsafe { abort() } }
    if a < b {
        if remainder { return a }
        return 0
    }
    if a <= 18446744073709551615 {
        if remainder { return (a as u64 % b as u64) as u128 }
        return (a as u64 / b as u64) as u128
    }
    var divisor = b
    var bit: u128 = 1
    while divisor <= (a >> 1) {
        divisor = divisor << 1
        bit = bit << 1
    }
    var rest = a
    var quotient: u128 = 0
    while bit != 0 {
        if rest >= divisor {
            rest -= divisor
            quotient = quotient | bit
        }
        bit = bit >> 1
        divisor = divisor >> 1
    }
    if remainder { return rest }
    return quotient
}

declare u128_div(a: u128, b: u128) -> u128 { return divide(a, b, false) }
declare u128_rem(a: u128, b: u128) -> u128 { return divide(a, b, true) }

declare u128_mul(a: u128, b: u128) -> u128 {
    var left = a
    var right = b
    var product: u128 = 0
    while right != 0 {
        if (right & 1) != 0 { product += left }
        right = right >> 1
        if right != 0 { left += left }
    }
    return product
}

declare magnitude(n: i128) -> u128 {
    if n < 0 { return (-(n + 1)) as u128 + 1 }
    return n as u128
}

declare with_sign(n: u128, negative: boolean) -> i128 {
    if negative && n != 0 { return -((n - 1) as i128) - 1 }
    return n as i128
}

declare i128_mul(a: i128, b: i128) -> i128 {
    return with_sign(u128_mul(magnitude(a), magnitude(b)), (a < 0) != (b < 0))
}

declare i128_div(a: i128, b: i128) -> i128 {
    return with_sign(u128_div(magnitude(a), magnitude(b)), (a < 0) != (b < 0))
}

declare i128_rem(a: i128, b: i128) -> i128 {
    if a == -170141183460469231731687303715884105728 && b == -1 { unsafe { abort() } }
    return with_sign(u128_rem(magnitude(a), magnitude(b)), a < 0)
}

-- Split at an exactly representable power of two. The final word cast
-- truncates any fractional part and checks the unsigned range.
declare f64_to_u128(value: f64) -> u128 {
    const base = 18446744073709551616.0
    if !(value >= 0.0) { unsafe { abort() } }
    const upper = (value / base) as u64
    const lower = (value - upper as f64 * base) as u64
    return (upper as u128 << 64) | lower as u128
}

declare f64_to_i128(value: f64) -> i128 {
    if value < 0.0 { return with_sign(f64_to_u128(-value), true) }
    return f64_to_u128(value) as i128
}

declare f32_to_i128(value: f32) -> i128 { return f64_to_i128(value as f64) }
declare f32_to_u128(value: f32) -> u128 { return f64_to_u128(value as f64) }

-- Retain the leading 64 bits and fold any discarded nonzero bits into
-- the low bit so the final integer-to-float rounding breaks ties correctly.
declare leading(n: u128) -> (u64, f64) {
    var bits = n
    var sticky: u128 = 0
    var scale = 1.0
    while bits > 18446744073709551615 {
        sticky = sticky | (bits & 1)
        bits = bits >> 1
        scale *= 2.0
    }
    return ((bits | sticky) as u64, scale)
}

declare u128_to_f64(n: u128) -> f64 {
    const parts = leading(n)
    return parts.0 as f64 * parts.1
}

declare u128_to_f32(n: u128) -> f32 {
    const parts = leading(n)
    return parts.0 as f32 * parts.1 as f32
}

declare i128_to_f64(n: i128) -> f64 {
    const v = u128_to_f64(magnitude(n))
    if n < 0 { return -v }
    return v
}

declare i128_to_f32(n: i128) -> f32 {
    const v = u128_to_f32(magnitude(n))
    if n < 0 { return -v }
    return v
}
