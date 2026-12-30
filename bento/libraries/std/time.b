-- Linux LP64 timespec consists of two consecutive signed longs.
extern "C" {
    declare malloc(size:usize):ptr<mut int>
    declare free(data:ptr<mut int>)
    declare clock_gettime(clock:i32, data:ptr<mut int>):i32
    declare nanosleep(duration:ptr<mut int>, remaining:ptr<mut int>):i32
}

declare timespec():ptr<mut int> {
    unsafe {
        const data = malloc(16)
        if data as usize == 0 { panic("timespec allocation failed") }
        return data
    }
}

declare read_ms(clock:i32):int {
    unsafe {
        const data = timespec()
        if clock_gettime(clock, data) != 0 { free(data); panic("clock unavailable") }
        const ms = *data * 1000 + *ptr_offset(data, 1) / 1000000
        free(data)
        return ms
    }
}

declare pub unix_ms():int { return read_ms(0) }
declare pub monotonic_ms():int { return read_ms(1) }
declare pub sleep_ms(ms:int):boolean {
    if ms < 0 { return false }
    unsafe {
        const data = timespec()
        *data = ms / 1000
        *ptr_offset(data, 1) = (ms % 1000) * 1000000
        const status = nanosleep(data, 0 as usize as ptr<mut int>)
        free(data)
        return status == 0
    }
}
