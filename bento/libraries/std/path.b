-- Lexical POSIX paths. All cuts are at ASCII separators or dots.
extern "C" {
    declare strndup(src:cstr, size:usize):ptr<mut u8>
}

declare part(text:ref string, start:usize, end:usize):string {
    unsafe {
        const p = strndup(ptr_offset(string_data(ref text), start), end - start)
        if p as usize == 0 { panic("path allocation failed") }
        return take_utf8(p)
    }
}

declare pub is_absolute(text:ref string):boolean {
    unsafe { return *string_data(ref text) == 47 }
}

declare pub join(base:ref string, child:ref string):string {
    if base == "" || is_absolute(ref child) { return child.clone() }
    if child == "" { return base.clone() }
    unsafe {
        const size = byte_count(ref base) as usize
        if *ptr_offset(string_data(ref base), size - 1) == 47 {
            return join_strings(ref base, ref child)
        }
    }
    return "{base}/{child}"
}

declare trim_end(data:cstr, size:usize):usize {
    var i = size
    unsafe {
        while i > 0 && *ptr_offset(data, i - 1) == 47 { i -= 1 }
    }
    return i
}

declare component(data:cstr, end:usize):usize {
    var i = end
    unsafe {
        while i > 0 && *ptr_offset(data, i - 1) != 47 { i -= 1 }
    }
    return i
}

declare pub parent(text:ref string):string {
    unsafe {
        const data = string_data(ref text)
        const end = trim_end(data, byte_count(ref text) as usize)
        const start = component(data, end)
        const stop = trim_end(data, start)
        if stop == 0 && is_absolute(ref text) { return "/" }
        return part(ref text, 0, stop)
    }
}

declare pub file_name(text:ref string):string {
    unsafe {
        const data = string_data(ref text)
        const end = trim_end(data, byte_count(ref text) as usize)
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
