extern "C" {
    declare bt_host_pid():i32
    declare bt_host_parent():i32
    declare exit(status:i32)
}

declare pub id():int { unsafe { return bt_host_pid() as int } }
declare pub parent_id():int { unsafe { return bt_host_parent() as int } }
declare pub exit_with(status:i32) { unsafe { exit(status) } }

extern "C" {
    declare malloc(size:usize):ptr<mut cstr>
    declare free(data:ptr<mut cstr>)
    declare bt_host_run(path:cstr, argv:ptr<mut cstr>):int
}

declare pub run(path:ref string, args:ref List<string>):Result<int,string> {
    unsafe {
        const size = args.len() as usize
        const argv = malloc((size + 2) * 8)
        if argv as usize == 0 { return Err("argument allocation failed") }
        const program = string_data(ref path)
        *argv = program
        var i = 0
        while i < args.len() {
            const arg = args.borrow(i)
            *ptr_offset(argv, i as usize + 1) = string_data(ref arg)
            i += 1
        }
        *ptr_offset(argv, size + 1) = 0 as usize as cstr
        const code = bt_host_run(program, argv)
        free(argv)
        if code < 0 { return Err("cannot run process or child terminated by signal") }
        return Ok(code)
    }
}
