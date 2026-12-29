//! The compiler passes one 16-byte cell per flattened leaf, matching the
//! aggregate return ABI. A tag per column describes recursive cleanup.
use super::{abort, bento_clone, bento_drop, c_void, free, malloc, ptr};
unsafe extern "C" {
    fn realloc(p: *mut c_void, bytes: usize) -> *mut c_void;
}

struct Heap {
    width: usize,
    len: usize,
    capacity: usize,
    data: *mut u8,
}

unsafe fn checked<T>(p: *mut T) -> *mut T {
    if p.is_null() {
        unsafe { abort() }
    }
    p
}

// All entry points are private to generated code. Non-null handles designate
// live allocations. Mutation requires exclusive access to the receiver.
#[unsafe(no_mangle)]
unsafe extern "C" fn bento_heap_new(width: usize) -> *mut Heap {
    unsafe {
        let p = checked(malloc(core::mem::size_of::<Heap>() + width).cast::<Heap>());
        p.write(Heap {
            width,
            len: 0,
            capacity: 0,
            data: ptr::null_mut(),
        });
        p
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn bento_heap_tag(p: *mut Heap, i: usize, tag: usize) {
    unsafe { p.add(1).cast::<u8>().add(i).write(tag as u8) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn bento_heap_len(p: *const Heap) -> usize {
    unsafe { (*p).len }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn bento_heap_at(p: *const Heap, i: usize) -> *mut u8 {
    unsafe {
        if i >= (*p).len {
            abort()
        }
        (*p).data.add(i * (*p).width * 16)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn bento_heap_push(p: *mut Heap) -> *mut u8 {
    unsafe {
        let h = &mut *p;
        if h.len == h.capacity {
            let capacity = if h.capacity == 0 { 1 } else { h.capacity * 2 };
            let stride = h.width * 16;
            if stride == 0 || capacity > isize::MAX as usize / stride {
                abort()
            }
            h.data = checked(realloc(h.data.cast(), capacity * stride).cast());
            h.capacity = capacity;
        }
        let dst = h.data.add(h.len * h.width * 16);
        h.len += 1;
        dst
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn bento_heap_pop(p: *mut Heap) -> *mut u8 {
    unsafe {
        if (*p).len == 0 {
            abort()
        }
        (*p).len -= 1;
        (*p).data.add((*p).len * (*p).width * 16)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn bento_heap_release(p: *mut Heap, row: *mut u8) {
    unsafe {
        for i in (0..(*p).width).rev() {
            let value = row.add(i * 16).cast::<*mut u8>();
            match *p.add(1).cast::<u8>().add(i) {
                1 if !(*value).is_null() => bento_drop((*value).cast()),
                2 => bento_heap_drop((*value).cast()),
                _ => {}
            }
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn bento_heap_clear(p: *mut Heap) {
    unsafe {
        while (*p).len != 0 {
            let row = bento_heap_pop(p);
            bento_heap_release(p, row);
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn bento_heap_drop(p: *mut Heap) {
    if !p.is_null() {
        unsafe {
            bento_heap_clear(p);
            free((*p).data.cast());
            free(p.cast());
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn bento_heap_clone(p: *const Heap) -> *mut Heap {
    if p.is_null() {
        return ptr::null_mut();
    }
    unsafe {
        let width = (*p).width;
        let copy = bento_heap_new(width);
        let tags = p.add(1).cast::<u8>();
        ptr::copy_nonoverlapping(tags, copy.add(1).cast::<u8>(), width);
        for n in 0..(*p).len {
            let src = bento_heap_at(p, n);
            let dst = bento_heap_push(copy);
            ptr::copy_nonoverlapping(src, dst, width * 16);
            for i in 0..width {
                let value = dst.add(i * 16).cast::<*mut u8>();
                match *tags.add(i) {
                    1 => *value = bento_clone((*value).cast()).cast(),
                    2 => *value = bento_heap_clone((*value).cast()).cast(),
                    _ => {}
                }
            }
        }
        copy
    }
}
