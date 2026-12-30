@bake(std.bytes)

extern "C" {
    declare kc_new(optimize:i32):int
    declare kc_error():cstr
    declare kc_free(handle:int):int
    declare kc_declare(handle:int, name:cstr, signature:cstr, imported:i32):int
    declare kc_define(handle:int, index:int, source:cstr):int
    declare kc_data(handle:int, name:cstr, data:cstr, size:usize):int
    declare kc_emit(handle:int, path:cstr):int
    declare malloc(size:usize):ptr<mut u8>
    declare free(data:ptr<mut u8>)
}

declare copy(text:ref string):ptr<mut u8> {
    const data = bytes.from_utf8(ref text)
    unsafe {
        const p = malloc((data.len() + 1) as usize)
        if p as usize == 0 { panic("allocation failed") }
        for i in 0..data.len() { *ptr_offset(p, i as usize) = data.get(i) }
        *ptr_offset(p, data.len() as usize) = 0
        return p
    }
}

pub declare error():string {
    var data = List<u8>.new()
    unsafe {
        const message = kc_error()
        while *ptr_offset(message, data.len() as usize) != 0 {
            const byte = *ptr_offset(message, data.len() as usize); data.push(byte)
        }
    }
    match bytes.to_utf8(ref data) {
        case Ok(text) { return text }
        case Err(_) { return "backend error" }
    }
}
pub declare create():int { unsafe { return kc_new(0) } }
pub declare release(h:int):int { unsafe { return kc_free(h) } }
pub declare symbol(h:int, name:string, signature:string, imported:i32):int {
    const n = copy(ref name)
    const s = copy(ref signature)
    unsafe {
        const id = kc_declare(h, n as cstr, s as cstr, imported)
        free(n)
        free(s)
        return id
    }
}
pub declare define(h:int, id:int, source:string):int {
    const p = copy(ref source)
    unsafe {
        const status = kc_define(h, id, p as cstr)
        free(p)
        return status
    }
}
pub declare data(h:int, name:string, text:string):int {
    const n = copy(ref name)
    const p = copy(ref text)
    const raw = bytes.from_utf8(ref text)
    unsafe {
        const id = kc_data(h, n as cstr, p as cstr, (raw.len() + 1) as usize)
        free(p)
        free(n)
        return id
    }
}
pub declare emit(h:int, path:string):int {
    const p = copy(ref path)
    unsafe {
        const status = kc_emit(h, p as cstr)
        free(p)
        return status
    }
}
