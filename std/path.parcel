-- Lexical host paths. All cuts are at ASCII separators or dots.
extern "C" {
    declare bt_host_windows():i32
    declare bt_host_part(src:cstr, size:usize):ptr<mut u8>
}

declare part(text:ref string, start:usize, end:usize):string {
    unsafe {
        const p = bt_host_part(ptr_offset(string_data(ref text), start), end - start)
        if p as usize == 0 { panic("path allocation failed") }
        return take_utf8(p)
    }
}

declare separator(byte:u8):boolean {
    unsafe { return byte == 47 || (byte == 92 && bt_host_windows() != 0) }
}

declare drive_root(data:cstr):boolean {
    unsafe {
        if bt_host_windows() == 0 { return false }
        const c = *data
        if !((c >= 65 && c <= 90) || (c >= 97 && c <= 122)) { return false }
        return *ptr_offset(data, 1) == 58 && separator(*ptr_offset(data, 2))
    }
}

declare pub is_absolute(text:ref string):boolean {
    unsafe { const data = string_data(ref text); return separator(*data) || drive_root(data) }
}

declare pub join(base:ref string, child:ref string):string {
    if base == "" || is_absolute(ref child) { return child.clone() }
    if child == "" { return base.clone() }
    unsafe {
        const size = byte_count(ref base) as usize
        if separator(*ptr_offset(string_data(ref base), size - 1)) {
            return join_strings(ref base, ref child)
        }
    }
    return "{base}/{child}"
}

declare trim_end(data:cstr, size:usize):usize {
    var i = size
    unsafe {
        while i > 0 && separator(*ptr_offset(data, i - 1)) { i -= 1 }
    }
    return i
}

declare component(data:cstr, end:usize):usize {
    var i = end
    unsafe {
        while i > 0 && !separator(*ptr_offset(data, i - 1)) { i -= 1 }
    }
    return i
}

declare pub parent(text:ref string):string {
    unsafe {
        const data = string_data(ref text)
        const end = trim_end(data, byte_count(ref text) as usize)
        const start = component(data, end)
        const stop = trim_end(data, start)
        if stop <= 2 && drive_root(data) { return part(ref text, 0, 3) }
        if stop == 0 && is_absolute(ref text) { return part(ref text, 0, 1) }
        return part(ref text, 0, stop)
    }
}

declare pub file_name(text:ref string):string {
    unsafe {
        const data = string_data(ref text)
        const end = trim_end(data, byte_count(ref text) as usize)
        if end == 2 && drive_root(data) { return "" }
        return part(ref text, component(data, end), end)
    }
}

declare pub extension(text:ref string):string {
    unsafe {
        const data = string_data(ref text)
        const end = trim_end(data, byte_count(ref text) as usize)
        const start = component(data, end)
        var i = end
        while i > start + 1 {
            if *ptr_offset(data, i - 1) == 46 { return part(ref text, i, end) }
            i -= 1
        }
        return ""
    }
}
