-- FILE handles stay private and close on both success and failure.
extern "C" {
    declare bt_host_open(name:cstr, mode:cstr):ptr<mut u8>
    declare fclose(stream:ptr<mut u8>):i32
    declare fread(dst:ptr<mut u8>, size:usize, count:usize, stream:ptr<mut u8>):usize
    declare fwrite(src:cstr, size:usize, count:usize, stream:ptr<mut u8>):usize
    declare ferror(stream:ptr<mut u8>):i32
    declare malloc(size:usize):ptr<mut u8>
    declare realloc(p:ptr<mut u8>, size:usize):ptr<mut u8>
    declare free(p:ptr<mut u8>)
    declare bt_host_access(name:cstr):i32
    declare bt_host_unlink(name:cstr):i32
    declare bt_host_mkdir(name:cstr):i32
    declare bt_host_rmdir(name:cstr):i32
    declare bt_host_move(src:cstr, dst:cstr):i32
}

declare pub exists(name:ref string):boolean {
    unsafe { return bt_host_access(string_data(ref name)) == 0 }
}

declare pub remove_file(name:ref string):Result<boolean,string> {
    unsafe {
        if bt_host_unlink(string_data(ref name)) != 0 { return Err("cannot remove file: {name}") }
    }
    return Ok(true)
}

declare pub create_dir(name:ref string):Result<boolean,string> {
    unsafe {
        if bt_host_mkdir(string_data(ref name)) != 0 { return Err("cannot create directory: {name}") }
    }
    return Ok(true)
}

declare pub remove_dir(name:ref string):Result<boolean,string> {
    unsafe {
        if bt_host_rmdir(string_data(ref name)) != 0 { return Err("cannot remove directory: {name}") }
    }
    return Ok(true)
}

declare pub move_file(src:ref string, dst:ref string):Result<boolean,string> {
    unsafe {
        if bt_host_move(string_data(ref src), string_data(ref dst)) != 0 {
            return Err("cannot rename {src} to {dst}")
        }
    }
    return Ok(true)
}

declare save(name:ref string, text:ref string, mode:cstr):Result<int,string> {
    unsafe {
        const stream = bt_host_open(string_data(ref name), mode)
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

declare pub read_to_string(name:ref string):Result<string,string> {
    unsafe {
        const stream = bt_host_open(string_data(ref name), c"rb")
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

declare save_bytes(name:ref string, items:ref List<u8>, mode:cstr):Result<int,string> {
    unsafe {
        const data = copy_out(ref items)
        if data as usize == 0 { return Err("allocation failed") }
        const stream = bt_host_open(string_data(ref name), mode)
        if stream as usize == 0 { free(data); return Err("cannot open for writing: {name}") }
        const count = fwrite(data as cstr, 1, items.len() as usize, stream)
        free(data)
        const status = fclose(stream)
        if count != items.len() as usize || status != 0 { return Err("cannot write: {name}") }
        return Ok(count as int)
    }
}

declare pub write_bytes(name:ref string, items:ref List<u8>):Result<int,string> {
    unsafe { return save_bytes(ref name, ref items, c"wb") }
}

declare pub append_bytes(name:ref string, items:ref List<u8>):Result<int,string> {
    unsafe { return save_bytes(ref name, ref items, c"ab") }
}

declare pub read_bytes(name:ref string):Result<List<u8>,string> {
    unsafe {
        const stream = bt_host_open(string_data(ref name), c"rb")
        if stream as usize == 0 { return Err("cannot open for reading: {name}") }
        const data = malloc(8192)
        if data as usize == 0 { fclose(stream); return Err("allocation failed") }
        var items:List<u8> = []
        while true {
            const count = fread(data, 1, 8192, stream)
            var i:usize = 0
            while i < count {
                items.push(*ptr_offset(data, i))
                i += 1
            }
            if count < 8192 { break }
        }
        free(data)
        const failed = ferror(stream)
        const status = fclose(stream)
        if failed != 0 || status != 0 { return Err("cannot read: {name}") }
        return Ok(items)
    }
}
extern "C" {
    declare bt_host_canonical(name:cstr):ptr<mut u8>
    declare bt_host_kind(name:cstr):i32
    declare bt_host_entries(name:cstr):ptr<mut u8>
    declare bt_host_entry(entries:ptr<mut u8>, index:usize):ptr<mut u8>
    declare bt_host_release(entries:ptr<mut u8>)
}

pub declare canonical(name:ref string):string {
    unsafe {
        const p = bt_host_canonical(string_data(ref name))
        if p as usize == 0 { return "" }
        return take_utf8(p)
    }
}
pub declare kind(name:ref string):int {
    unsafe { return bt_host_kind(string_data(ref name)) as int }
}
pub declare entries(dir:ref string):List<string> {
    var out = List<string>.new()
    unsafe {
        const entries = bt_host_entries(string_data(ref dir))
        if entries as usize == 0 { return out }
        var i:usize = 0
        loop {
            const p = bt_host_entry(entries, i)
            if p as usize == 0 { break }
            const name = take_utf8(p)
            out.push(name)
            i += 1
        }
        bt_host_release(entries)
    }
    return out
}
