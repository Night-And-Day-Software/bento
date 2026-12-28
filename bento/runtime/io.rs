//! Native helpers for the 64-bit Bento ABI. Only libc is needed at link time.
#![no_std]
#![cfg_attr(bento_trace, no_main)]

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
/// The source must point to a live NUL-terminated string for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bento_clone(source: *const c_char) -> *mut c_char {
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
