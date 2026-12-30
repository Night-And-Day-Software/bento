extern "C" {
    declare getpid():i32
    declare getppid():i32
    declare exit(status:i32)
}

declare pub id():int { unsafe { return getpid() as int } }
declare pub parent_id():int { unsafe { return getppid() as int } }
declare pub exit_with(status:i32) { unsafe { exit(status) } }

extern "C" {
    declare malloc(size:usize):ptr<mut cstr>
    declare free(data:ptr<mut cstr>)
    declare fork():i32
    declare execv(path:cstr, argv:ptr<mut cstr>):i32
    declare _exit(status:i32)
    declare waitpid(pid:i32, status:ptr<mut i32>, flags:i32):i32
    declare __errno_location():ptr<mut i32>
}

-- Build argv before fork. Only execv and _exit run in the child.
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
        const pid = fork()
        if pid == 0 {
            execv(program, argv)
            _exit(127)
        }
        if pid < 0 { free(argv); return Err("cannot create process") }
        -- The parent no longer needs argv. Reuse its aligned storage for waitpid.
        const status = argv as usize as ptr<mut i32>
        while waitpid(pid, status, 0) < 0 {
            if *__errno_location() != 4 { free(argv); return Err("cannot wait for process") }
        }
        const code = *status as int
        free(argv)
        if code % 128 != 0 { return Err("child terminated by signal") }
        return Ok(code / 256)
    }
}
