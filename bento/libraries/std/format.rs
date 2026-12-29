//! Formatting accepts only compiler-validated styles. User text never serves
//! as a libc format string. Every returned string has one Bento owner.
use super::{CStr, abort, bento_drop, c_char, c_int, malloc, ptr};

unsafe extern "C" {
    fn snprintf(dst: *mut c_char, size: usize, format: *const c_char, ...) -> c_int;
}

unsafe fn allocate(len: usize) -> *mut u8 {
    unsafe {
        if len >= isize::MAX as usize {
            abort()
        }
        let p = malloc(len + 1).cast::<u8>();
        if p.is_null() {
            abort()
        }
        *p.add(len) = 0;
        p
    }
}

unsafe fn finish(p: *mut u8) -> *mut c_char {
    #[cfg(bento_trace)]
    unsafe {
        super::trace::record('+', p.cast())
    };
    p.cast()
}

// Negative widths request zero padding after a possible minus sign.
fn padded(bytes: &[u8], width: i64) -> *mut c_char {
    let chars = bytes.iter().filter(|&&b| b & 0xc0 != 0x80).count();
    let pad = (width.unsigned_abs() as usize).saturating_sub(chars);
    unsafe {
        let dst = allocate(bytes.len() + pad);
        let sign = usize::from(width < 0 && bytes.first() == Some(&b'-'));
        ptr::copy_nonoverlapping(bytes.as_ptr(), dst, sign);
        ptr::write_bytes(dst.add(sign), if width < 0 { b'0' } else { b' ' }, pad);
        ptr::copy_nonoverlapping(
            bytes.as_ptr().add(sign),
            dst.add(sign + pad),
            bytes.len() - sign,
        );
        finish(dst)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn bento_format_string(value: *mut c_char, width: i64) -> *mut c_char {
    unsafe {
        let result = padded(CStr::from_ptr(value).to_bytes(), width);
        bento_drop(value);
        result
    }
}

#[unsafe(no_mangle)]
extern "C" fn bento_format_bool(value: u64, width: i64) -> *mut c_char {
    padded(if value == 0 { b"false" } else { b"true" }, width)
}

#[unsafe(no_mangle)]
extern "C" fn bento_format_char(value: u64, width: i64) -> *mut c_char {
    let Some(c) = char::from_u32(value as u32) else {
        unsafe { abort() }
    };
    // The bootstrap string ABI uses a NUL terminator.
    if c == '\0' {
        return padded(br"\0", width);
    }
    let mut buf = [0; 4];
    padded(c.encode_utf8(&mut buf).as_bytes(), width)
}

#[unsafe(no_mangle)]
extern "C" fn bento_format_int(value: u128, signed: u64, style: u64, width: i64) -> *mut c_char {
    let negative = signed != 0 && (value as i128) < 0;
    let mut n = if negative {
        value.wrapping_neg()
    } else {
        value
    };
    let radix = match style as u8 {
        b'x' | b'X' => 16,
        b'o' => 8,
        b'b' => 2,
        _ => 10,
    };
    let alpha = if style == b'X' as u64 { b'A' } else { b'a' };
    let mut buf = [0u8; 129];
    // A u128 has at most 128 binary digits plus an optional sign.
    unsafe {
        let end = buf.as_mut_ptr().add(buf.len());
        let mut p = end;
        loop {
            let d = (n % radix) as u8;
            p = p.sub(1);
            *p = if d < 10 { b'0' + d } else { alpha + d - 10 };
            n /= radix;
            if n == 0 {
                break;
            }
        }
        if negative {
            p = p.sub(1);
            *p = b'-';
        }
        padded(
            core::slice::from_raw_parts(p, end.offset_from(p) as usize),
            width,
        )
    }
}

#[unsafe(no_mangle)]
extern "C" fn bento_format_float(
    value: f64,
    style: u64,
    precision: i64,
    width: i64,
) -> *mut c_char {
    let fmt = match style as u8 {
        b'e' => c"%.*e",
        b'E' => c"%.*E",
        b'f' => c"%.*f",
        _ => c"%.*g",
    };
    let mut buf = [0u8; 400];
    unsafe {
        let len = snprintf(
            buf.as_mut_ptr().cast(),
            buf.len(),
            fmt.as_ptr(),
            precision as c_int,
            value,
        ) as usize;
        if len >= buf.len() {
            abort()
        }
        padded(core::slice::from_raw_parts(buf.as_ptr(), len), width)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn bento_join(parts: *const *mut c_char, count: usize) -> *mut c_char {
    unsafe {
        let parts = core::slice::from_raw_parts(parts, count);
        let mut size = 0usize;
        for &part in parts {
            let Some(next) = size.checked_add(CStr::from_ptr(part).to_bytes().len()) else {
                abort()
            };
            size = next;
        }
        let dst = allocate(size);
        let mut cursor = dst;
        for &part in parts {
            let bytes = CStr::from_ptr(part).to_bytes();
            ptr::copy_nonoverlapping(bytes.as_ptr(), cursor, bytes.len());
            cursor = cursor.add(bytes.len());
            bento_drop(part);
        }
        finish(dst)
    }
}
