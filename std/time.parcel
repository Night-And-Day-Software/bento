extern "C" {
    declare bt_host_time(elapsed:i32):int
    declare bt_host_sleep(ms:int):i32
}

declare read_ms(elapsed:i32):int {
    unsafe {
        const ms = bt_host_time(elapsed)
        if ms == -1 { panic("clock unavailable") }
        return ms
    }
}
declare pub unix_ms():int { return read_ms(0) }
declare pub monotonic_ms():int { return read_ms(1) }
declare pub sleep_ms(ms:int):boolean {
    if ms < 0 { return false }
    unsafe { return bt_host_sleep(ms) == 0 }
}
