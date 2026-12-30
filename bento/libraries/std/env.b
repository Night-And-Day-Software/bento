extern "C" {
    declare getenv(name:cstr):cstr
    declare getcwd(buf:ptr<mut u8>, size:usize):ptr<mut u8>
    declare strlen(data:cstr):usize
    declare strdup(data:cstr):ptr<mut u8>
    declare free(data:ptr<mut u8>)
}

declare pub get(name:ref string):Option<string> {
    unsafe {
        const data = getenv(string_data(ref name))
        if data as usize == 0 { return None }
        if !valid_text(data, strlen(data)) { return None }
        const owned = strdup(data)
        if owned as usize == 0 { panic("environment allocation failed") }
        return Some(take_utf8(owned))
    }
}

declare pub current_dir():Result<string,string> {
    unsafe {
        const data = getcwd(0 as usize as ptr<mut u8>, 0)
        if data as usize == 0 { return Err("cannot read current directory") }
        const view = data as cstr
        if !valid_text(view, strlen(view)) {
            free(data)
            return Err("expected UTF-8 directory")
        }
        return Ok(take_utf8(data))
    }
}
