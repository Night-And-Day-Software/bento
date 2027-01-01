-- Private 64-bit heap header. Four words hold width, length, capacity and
-- the data address. Each column has one tag byte after the header.
declare heap_new(width: usize) -> ptr<mut usize> {
    unsafe {
        const h = allocate(32 + width) as ptr<mut usize>
        *h = width
        *ptr_offset(h, 1) = 0
        *ptr_offset(h, 2) = 0
        *ptr_offset(h, 3) = 0
        return h
    }
}

declare tags(h: ptr<mut usize>) -> ptr<mut u8> {
    unsafe { return ptr_offset(h, 4) as ptr<mut u8> }
}

declare heap_tag(h: ptr<mut usize>, i: usize, tag: usize) {
    unsafe { *ptr_offset(tags(h), i) = tag as u8 }
}

declare heap_len(h: ptr<mut usize>) -> usize {
    unsafe { return *ptr_offset(h, 1) }
}

declare data(h: ptr<mut usize>) -> ptr<mut u8> {
    unsafe { return *ptr_offset(h, 3) as ptr<mut u8> }
}

declare row(h: ptr<mut usize>, i: usize) -> ptr<mut u8> {
    unsafe { return ptr_offset(data(h), i * *h * 16) }
}

declare heap_at(h: ptr<mut usize>, i: usize) -> ptr<mut u8> {
    if i >= heap_len(h) { unsafe { abort() } }
    return row(h, i)
}

declare heap_push(h: ptr<mut usize>) -> ptr<mut u8> {
    unsafe {
        const n = heap_len(h)
        if n == *ptr_offset(h, 2) {
            var capacity: usize = 1
            if n != 0 { capacity = n * 2 }
            const bytes = capacity * *h * 16
            if bytes == 0 || bytes > 9223372036854775807 { abort() }
            const dst = checked(realloc(data(h), bytes))
            *ptr_offset(h, 3) = dst as usize
            *ptr_offset(h, 2) = capacity
        }
        *ptr_offset(h, 1) = n + 1
        return row(h, n)
    }
}

declare heap_pop(h: ptr<mut usize>) -> ptr<mut u8> {
    unsafe {
        const n = heap_len(h)
        if n == 0 { abort() }
        *ptr_offset(h, 1) = n - 1
        return row(h, n - 1)
    }
}

-- Visit only owner cells. A zero address denotes an inactive enum payload.
declare heap_release(h: ptr<mut usize>, base: ptr<mut u8>) {
    unsafe {
        var i = *h
        while i != 0 {
            i -= 1
            const tag = *ptr_offset(tags(h), i)
            if tag != 0 {
                const address = *(ptr_offset(base, i * 16) as ptr<const usize>)
                if tag == 1 && address != 0 { drop(address as ptr<mut u8>) }
                if tag == 2 { heap_drop(address as ptr<mut usize>) }
            }
        }
    }
}

declare heap_clear(h: ptr<mut usize>) {
    while heap_len(h) != 0 { heap_release(h, heap_pop(h)) }
}

declare heap_drop(h: ptr<mut usize>) {
    unsafe {
        if h as usize != 0 {
            heap_clear(h)
            free(data(h))
            free(h as ptr<mut u8>)
        }
    }
}

declare heap_clone(h: ptr<mut usize>) -> ptr<mut usize> {
    unsafe {
        if h as usize == 0 { return h }
        const width = *h
        const copy = heap_new(width)
        memcpy(tags(copy), tags(h) as cstr, width)
        var n: usize = 0
        while n < heap_len(h) {
            const dst = heap_push(copy)
            memcpy(dst, heap_at(h, n) as cstr, width * 16)
            var i: usize = 0
            while i < width {
                const cell = ptr_offset(dst, i * 16) as ptr<mut usize>
                const tag = *ptr_offset(tags(h), i)
                if tag == 1 { *cell = clone(*cell as cstr) as usize }
                if tag == 2 { *cell = heap_clone(*cell as ptr<mut usize>) as usize }
                i += 1
            }
            n += 1
        }
        return copy
    }
}
