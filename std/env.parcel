extern "C" {
    declare bt_host_env(name:cstr):ptr<mut u8>
    declare bt_host_cwd():ptr<mut u8>
    declare strlen(data:cstr):usize
    declare free(data:ptr<mut u8>)
}

declare pub get(name:ref string):Option<string> {
    unsafe {
        const owned = bt_host_env(string_data(ref name))
        if owned as usize == 0 { return None }
        const data = owned as cstr
        if !valid_text(data, strlen(data)) { free(owned); return None }
        return Some(take_utf8(owned))
    }
}

declare pub current_dir():Result<string,string> {
    unsafe {
        const data = bt_host_cwd()
        if data as usize == 0 { return Err("cannot read current directory") }
        const view = data as cstr
        if !valid_text(view, strlen(view)) {
            free(data)
            return Err("expected UTF-8 directory")
        }
        return Ok(take_utf8(data))
    }
}
