-- FILE handles stay private and close on both success and failure.
extern "C" {
    declare fopen(name:cstr, mode:cstr):ptr<mut u8>
    declare fclose(stream:ptr<mut u8>):i32
    declare fread(dst:ptr<mut u8>, size:usize, count:usize, stream:ptr<mut u8>):usize
    declare fwrite(src:cstr, size:usize, count:usize, stream:ptr<mut u8>):usize
    declare ferror(stream:ptr<mut u8>):i32
    declare malloc(size:usize):ptr<mut u8>
    declare realloc(p:ptr<mut u8>, size:usize):ptr<mut u8>
    declare free(p:ptr<mut u8>)
    declare access(name:cstr, mode:i32):i32
    declare unlink(name:cstr):i32
    declare mkdir(name:cstr, mode:u32):i32
    declare rmdir(name:cstr):i32
    declare rename(src:cstr, dst:cstr):i32
}

declare pub exists(name:ref string):boolean {
    unsafe { return access(string_data(ref name), 0) == 0 }
}

declare pub remove_file(name:ref string):Result<boolean,string> {
    unsafe {
        if unlink(string_data(ref name)) != 0 { return Err("cannot remove file: {name}") }
    }
    return Ok(true)
}

declare pub create_dir(name:ref string):Result<boolean,string> {
    unsafe {
        if mkdir(string_data(ref name), 511) != 0 { return Err("cannot create directory: {name}") }
    }
    return Ok(true)
}

declare pub remove_dir(name:ref string):Result<boolean,string> {
    unsafe {
        if rmdir(string_data(ref name)) != 0 { return Err("cannot remove directory: {name}") }
    }
    return Ok(true)
}

declare pub move_file(src:ref string, dst:ref string):Result<boolean,string> {
    unsafe {
        if rename(string_data(ref src), string_data(ref dst)) != 0 {
            return Err("cannot rename {src} to {dst}")
        }
    }
    return Ok(true)
}

declare save(name:ref string, text:ref string, mode:cstr):Result<int,string> {
    unsafe {
        const stream = fopen(string_data(ref name), mode)
        if stream as usize == 0 { return Err("cannot open for writing: {name}") }
        const size = byte_count(ref text) as usize
        const count = fwrite(string_data(ref text), 1, size, stream)
        const status = fclose(stream)
        if count != size || status != 0 { return Err("cannot write: {name}") }
        return Ok(count as int)
    }
}

declare pub write(name:ref string, text:ref string):Result<int,string> {
    unsafe { return save(ref name, ref text, c"wb") }
}

declare pub append(name:ref string, text:ref string):Result<int,string> {
    unsafe { return save(ref name, ref text, c"ab") }
}

-- Restrict the first continuation byte to exclude overlong encodings,
-- UTF-16 surrogates and code points above U+10FFFF.
declare valid_text(data:cstr, size:usize):boolean {
    var i:usize = 0
    unsafe {
        while i < size {
            const lead = *ptr_offset(data, i)
            i += 1
            if lead == 0 { return false }
            if lead >= 128 {
                if lead < 194 || lead > 244 { return false }
                var count:usize = 1
                if lead >= 224 { count = 2 }
                if lead >= 240 { count = 3 }
                if size - i < count { return false }
                const second = *ptr_offset(data, i)
                if lead == 224 && second < 160 { return false }
                if lead == 237 && second >= 160 { return false }
                if lead == 240 && second < 144 { return false }
                if lead == 244 && second >= 144 { return false }
                while count > 0 {
                    const byte = *ptr_offset(data, i)
                    if byte < 128 || byte > 191 { return false }
                    i += 1
                    count -= 1
                }
            }
        }
    }
    return true
}

declare pub read_to_string(name:ref string):Result<string,string> {
    unsafe {
        const stream = fopen(string_data(ref name), c"rb")
        if stream as usize == 0 { return Err("cannot open for reading: {name}") }
        var capacity:usize = 4096
        var data = malloc(capacity + 1)
        if data as usize == 0 { fclose(stream); return Err("allocation failed") }
        var size:usize = 0
        while true {
            const count = fread(ptr_offset(data, size), 1, capacity - size, stream)
            size += count
            if size < capacity { break }
            if capacity >= 4611686018427387904 {
                free(data); fclose(stream); return Err("file too large")
            }
            capacity *= 2
            const larger = realloc(data, capacity + 1)
            if larger as usize == 0 {
                free(data); fclose(stream); return Err("allocation failed")
            }
            data = larger
        }
        const failed = ferror(stream)
        const status = fclose(stream)
        if failed != 0 || status != 0 {
            free(data)
            return Err("cannot read: {name}")
        }
        if !valid_text(data as cstr, size) {
            free(data)
            return Err("expected UTF-8 text without NUL: {name}")
        }
        *ptr_offset(data, size) = 0
        return Ok(take_utf8(data))
    }
}
