-- Native output helpers. The compiler gives these functions private symbols.
extern "C" {
    declare puts(text: cstr) -> i32
    declare putchar(byte: i32) -> i32
}

declare print_boolean(value: int) {
    unsafe {
        if value == 0 { puts(c"false") } else { puts(c"true") }
    }
}

declare digits(value: u128) {
    if value >= 10 { digits(value / 10) }
    unsafe { putchar(48 + (value % 10) as i32) }
}

declare print_u128(value: u128) {
    digits(value)
    unsafe { putchar(10) }
}

declare print_i128(value: i128) {
    if value < 0 {
        unsafe { putchar(45) }
        -- Avoid negating the minimum signed value.
        print_u128((-(value + 1)) as u128 + 1)
    } else {
        print_u128(value as u128)
    }
}

declare println(value: int) { print_i128(value as i128) }
declare print_unsigned(value: u64) { print_u128(value as u128) }

-- The compiler has already rejected invalid Unicode scalars.
declare encode(code: u64, dst: ptr<mut u8>) -> usize {
    unsafe {
        if code < 128 {
            *dst = code as u8
            return 1
        }
        var length: usize = 2
        var lead: u64 = 192
        if code >= 2048 {
            length = 3
            lead = 224
        }
        if code >= 65536 {
            length = 4
            lead = 240
        }
        var bits = code
        var index = length - 1
        while index != 0 {
            *ptr_offset(dst, index) = (128 | (bits & 63)) as u8
            bits = bits >> 6
            index -= 1
        }
        *dst = (lead | bits) as u8
        return length
    }
}

declare print_char(code: u64) {
    unsafe {
        const temp = allocate(4)
        const length = encode(code, temp)
        var i: usize = 0
        while i < length {
            putchar(*ptr_offset(temp, i) as i32)
            i += 1
        }
        free(temp)
        putchar(10)
    }
}
