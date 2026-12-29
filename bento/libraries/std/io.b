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

-- Bento char values have already been checked for Unicode scalar validity.
declare print_char(code: u64) {
    unsafe {
        if code < 128 {
            putchar(code as i32)
        } else {
            if code < 2048 {
                putchar((192 | (code >> 6)) as i32)
            } else {
                if code < 65536 {
                    putchar((224 | (code >> 12)) as i32)
                } else {
                    putchar((240 | (code >> 18)) as i32)
                    continuation(code >> 12)
                }
                continuation(code >> 6)
            }
            continuation(code)
        }
        putchar(10)
    }
}

declare continuation(code: u64) {
    unsafe { putchar((128 | (code & 63)) as i32) }
}
