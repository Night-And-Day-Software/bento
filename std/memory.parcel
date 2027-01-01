-- Raw allocations belong to the caller. Only finished strings enter the trace.
extern "C" {
    declare malloc(bytes: usize) -> ptr<mut u8>
    declare realloc(p: ptr<mut u8>, bytes: usize) -> ptr<mut u8>
    declare free(p: ptr<mut u8>)
    declare memcpy(dst: ptr<mut u8>, src: cstr, bytes: usize) -> ptr<mut u8>
    declare strlen(text: cstr) -> usize
    declare write(fd: i32, text: cstr, size: usize) -> isize
    declare abort()
}

declare checked(p: ptr<mut u8>) -> ptr<mut u8> {
    unsafe {
        if p as usize == 0 { abort() }
    }
    return p
}

declare allocate(size: usize) -> ptr<mut u8> {
    unsafe {
        if size > 9223372036854775807 { abort() }
        return checked(malloc(size))
    }
}

declare buffer(length: usize) -> ptr<mut u8> {
    const p = allocate(length + 1)
    unsafe { *ptr_offset(p, length) = 0 }
    return p
}

declare finish(p: ptr<mut u8>) -> ptr<mut u8> {
    unsafe { runtime_event(43, p as cstr) }
    return p
}

declare clone(text: cstr) -> ptr<mut u8> {
    unsafe {
        if text as usize == 0 { return text as ptr<mut u8> }
        const size = strlen(text) + 1
        return finish(memcpy(allocate(size), text, size))
    }
}

declare drop(text: ptr<mut u8>) {
    unsafe {
        runtime_event(45, text as cstr)
        free(text)
    }
}

declare print_string(text: cstr) {
    unsafe {
        runtime_event(61, text)
        puts(text)
    }
}

declare fail(message: cstr) {
    unsafe {
        write(2, message, strlen(message))
        write(2, c"\n", 1)
        abort()
    }
}

declare concat(left: cstr, right: cstr) -> ptr<mut u8> {
    unsafe {
        const a = strlen(left)
        const b = strlen(right)
        const dst = buffer(a + b)
        memcpy(dst, left, a)
        memcpy(ptr_offset(dst, a), right, b)
        return finish(dst)
    }
}

declare join(parts: ptr<const usize>, count: usize) -> ptr<mut u8> {
    unsafe {
        var size: usize = 0
        var i: usize = 0
        while i < count {
            size += strlen(*ptr_offset(parts, i) as cstr)
            i += 1
        }
        const dst = buffer(size)
        var cursor = dst
        i = 0
        while i < count {
            const part = *ptr_offset(parts, i) as cstr
            const n = strlen(part)
            memcpy(cursor, part, n)
            cursor = ptr_offset(cursor, n)
            drop(part as ptr<mut u8>)
            i += 1
        }
        return finish(dst)
    }
}

declare hash_text(text:cstr):u64 {
    var hash:u64 = 5381
    var i:usize = 0
    unsafe {
        while *ptr_offset(text, i) != 0 {
            hash = hash.wrapping_mul(33)
            hash = hash.wrapping_add(*ptr_offset(text, i) as u64)
            i += 1
        }
    }
    return hash
}
