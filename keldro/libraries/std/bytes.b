extern "C" {
    declare malloc(size:usize):ptr<mut u8>
    declare free(data:ptr<mut u8>)
}

declare pub from_utf8(text:ref string):List<u8> {
    unsafe { return copy_in(string_data(ref text), byte_count(ref text) as usize) }
}

declare pub to_utf8(items:ref List<u8>):Result<string,string> {
    unsafe {
        const data = copy_out(ref items)
        if data as usize == 0 { return Err("allocation failed") }
        if !valid_text(data as cstr, items.len() as usize) {
            free(data)
            return Err("expected UTF-8 text without NUL")
        }
        return Ok(take_utf8(data))
    }
}

declare append_integer(items:ref mut List<u8>, value:u64, width:int, little:boolean) {
    var factor:u64 = 1
    var i = 1
    while i < width {
        factor *= 256
        i += 1
    }
    var rest = value
    while factor > 0 {
        if little {
            items.push((rest % 256) as u8)
            rest = rest / 256
        } else {
            items.push((rest / factor) as u8)
            rest = rest % factor
        }
        factor = factor / 256
    }
}

declare read_integer(items:ref List<u8>, offset:int, width:int, little:boolean):Result<u64,string> {
    if offset < 0 || offset > items.len() - width { return Err("invalid byte range") }
    var value:u64 = 0
    var i = 0
    while i < width {
        var index = i
        if little { index = width - 1 - i }
        value = value * 256 + items.get(offset + index) as u64
        i += 1
    }
    return Ok(value)
}

declare pub push_u16_le(items:ref mut List<u8>, value:u16) {
    append_integer(ref mut items, value as u64, 2, true)
}

declare pub read_u16_le(items:ref List<u8>, offset:int):Result<u16,string> {
    const value = read_integer(ref items, offset, 2, true)?
    return Ok(value as u16)
}

declare pub push_u16_be(items:ref mut List<u8>, value:u16) {
    append_integer(ref mut items, value as u64, 2, false)
}

declare pub read_u16_be(items:ref List<u8>, offset:int):Result<u16,string> {
    const value = read_integer(ref items, offset, 2, false)?
    return Ok(value as u16)
}

declare pub push_u32_le(items:ref mut List<u8>, value:u32) {
    append_integer(ref mut items, value as u64, 4, true)
}

declare pub read_u32_le(items:ref List<u8>, offset:int):Result<u32,string> {
    const value = read_integer(ref items, offset, 4, true)?
    return Ok(value as u32)
}

declare pub push_u32_be(items:ref mut List<u8>, value:u32) {
    append_integer(ref mut items, value as u64, 4, false)
}

declare pub read_u32_be(items:ref List<u8>, offset:int):Result<u32,string> {
    const value = read_integer(ref items, offset, 4, false)?
    return Ok(value as u32)
}

declare pub push_u64_le(items:ref mut List<u8>, value:u64) {
    append_integer(ref mut items, value, 8, true)
}

declare pub read_u64_le(items:ref List<u8>, offset:int):Result<u64,string> {
    return read_integer(ref items, offset, 8, true)
}

declare pub push_u64_be(items:ref mut List<u8>, value:u64) {
    append_integer(ref mut items, value, 8, false)
}

declare pub read_u64_be(items:ref List<u8>, offset:int):Result<u64,string> {
    return read_integer(ref items, offset, 8, false)
}
