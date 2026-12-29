//! Native helpers for the 64-bit Bento ABI. Only libc is needed at link time.
#![no_std]
#![cfg_attr(bento_trace, no_main)]

mod format;
mod heap;
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
};

#[cfg(bento_trace)]
extern crate std;
#[cfg(bento_trace)]
mod trace;

unsafe extern "C" {
    fn puts(text: *const c_char) -> c_int;
    fn printf(format: *const c_char, ...) -> c_int;
    fn malloc(size: usize) -> *mut c_void;
    fn free(value: *mut c_void);
    fn abort() -> !;
}

#[unsafe(no_mangle)]
pub extern "C" fn bento_println(value: i64) {
    // The C format expects a signed long long on supported 64-bit targets.
    unsafe { printf(c"%lld\n".as_ptr(), value as core::ffi::c_longlong) };
}

#[unsafe(no_mangle)]
pub extern "C" fn bento_print_boolean(value: i64) {
    let text = if value == 0 { c"false" } else { c"true" };
    unsafe { puts(text.as_ptr()) };
}

/// # Safety
/// The source must be a live NUL-terminated string or an inactive enum slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bento_clone(source: *const c_char) -> *mut c_char {
    if source.is_null() {
        return ptr::null_mut();
    }
    let bytes = unsafe { CStr::from_ptr(source) }.to_bytes_with_nul();
    let copy = unsafe { malloc(bytes.len()) }.cast::<c_char>();
    if copy.is_null() {
        unsafe { abort() }
    }
    // The fresh allocation is disjoint from the live input and includes its NUL.
    unsafe { ptr::copy_nonoverlapping(source, copy, bytes.len()) };
    #[cfg(bento_trace)]
    unsafe {
        trace::record('+', copy)
    };
    copy
}

/// # Safety
/// The caller must own a live allocation returned by bento_clone, or pass null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bento_drop(value: *mut c_char) {
    #[cfg(bento_trace)]
    unsafe {
        trace::record('-', value)
    };
    unsafe { free(value.cast()) };
}

/// # Safety
/// The value must point to a live NUL-terminated string for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bento_print_string(value: *const c_char) {
    #[cfg(trace_reads)]
    unsafe {
        trace::record('=', value)
    };
    unsafe { puts(value) };
}

unsafe extern "C" {
    fn putchar(c: c_int) -> c_int;
}

#[unsafe(no_mangle)]
pub extern "C" fn bento_print_unsigned(v: u64) {
    unsafe {
        printf(c"%llu\n".as_ptr(), v as core::ffi::c_ulonglong);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn bento_print_f32(v: f32) {
    unsafe {
        printf(c"%.7g\n".as_ptr(), v as f64);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn bento_print_f64(v: f64) {
    unsafe {
        printf(c"%.15g\n".as_ptr(), v);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn bento_print_char(v: u64) {
    let Some(c) = char::from_u32(v as u32) else {
        unsafe { abort() }
    };
    for byte in c.encode_utf8(&mut [0; 4]).bytes() {
        unsafe {
            putchar(byte.into());
        }
    }
    unsafe {
        putchar(10);
    }
}
fn digits(n: u128) {
    if n >= 10 {
        digits(n / 10)
    }
    unsafe {
        putchar(48 + (n % 10) as c_int);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn bento_print_u128(v: u128) {
    digits(v);
    unsafe {
        putchar(10);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn bento_print_i128(v: i128) {
    if v < 0 {
        unsafe {
            putchar(45);
        }
    }
    bento_print_u128(v.unsigned_abs());
}

macro_rules! checked {
    ($name:ident,$ty:ty,$op:ident) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn $name(a: $ty, b: $ty) -> $ty {
            match a.$op(b) {
                Some(v) => v,
                None => unsafe { abort() },
            }
        }
    };
}
checked!(bento_i128_mul, i128, checked_mul);
checked!(bento_i128_div, i128, checked_div);
checked!(bento_i128_rem, i128, checked_rem);
checked!(bento_u128_mul, u128, checked_mul);
checked!(bento_u128_div, u128, checked_div);
checked!(bento_u128_rem, u128, checked_rem);

macro_rules! wide_float {
    ($encode:ident,$decode:ident,$int:ty,$float:ty) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn $encode(v: $int) -> $float {
            v as $float
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn $decode(v: $float) -> $int {
            // MAX rounds up to the first unrepresentable power of two.
            if !(v >= <$int>::MIN as $float && v < <$int>::MAX as $float) {
                unsafe { abort() }
            }
            v as $int
        }
    };
}
wide_float!(bento_i128_to_f32, bento_f32_to_i128, i128, f32);
wide_float!(bento_u128_to_f32, bento_f32_to_u128, u128, f32);
wide_float!(bento_i128_to_f64, bento_f64_to_i128, i128, f64);
wide_float!(bento_u128_to_f64, bento_f64_to_u128, u128, f64);

/// # Safety
/// The message must be a live, NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bento_panic(message: *const c_char) -> ! {
    unsafe extern "C" {
        fn write(fd: c_int, buf: *const c_void, len: usize) -> isize;
    }
    unsafe {
        let bytes = CStr::from_ptr(message).to_bytes();
        write(2, message.cast(), bytes.len());
        write(2, c"\n".as_ptr().cast(), 1);
        abort()
    }
}

/// # Safety
/// Both inputs must point to live NUL-terminated strings for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bento_concat(left: *const c_char, right: *const c_char) -> *mut c_char {
    let a = unsafe { CStr::from_ptr(left) }.to_bytes();
    let b = unsafe { CStr::from_ptr(right) }.to_bytes_with_nul();
    let Some(size) = a
        .len()
        .checked_add(b.len())
        .filter(|&n| n <= isize::MAX as usize)
    else {
        unsafe { abort() }
    };
    let result = unsafe { malloc(size) }.cast::<u8>();
    if result.is_null() {
        unsafe { abort() }
    }
    unsafe {
        ptr::copy_nonoverlapping(a.as_ptr(), result, a.len());
        ptr::copy_nonoverlapping(b.as_ptr(), result.add(a.len()), b.len());
    }
    #[cfg(bento_trace)]
    unsafe {
        trace::record('+', result.cast())
    };
    result.cast()
}
