//! Test-only allocation identities distinguish clones and reused addresses.
use core::ffi::{CStr, c_char};
use std::{sync::Mutex, vec::Vec};

static LIVE: Mutex<Vec<Option<usize>>> = Mutex::new(Vec::new());

// Safety: value must point to a live, NUL-terminated runtime string.
pub(super) unsafe fn record(event: char, value: *const c_char) {
    let mut live = LIVE.lock().unwrap();
    let address = Some(value.addr());
    let id = if event == '+' {
        assert!(!live.contains(&address));
        live.push(address);
        live.len() - 1
    } else {
        live.iter()
            .position(|&slot| slot == address)
            .expect("read or release of a dead allocation")
    };
    // The caller records releases before freeing the checked allocation.
    let text = unsafe { CStr::from_ptr(value) }.to_str().unwrap();
    std::eprintln!("{event}{id} {text}");
    if event == '-' {
        live[id] = None;
    }
}
