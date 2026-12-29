@bake(std.io)
extern "C" {
    declare malloc(bytes:usize):ptr<mut cstr>
    declare free(p:ptr<mut cstr>)
    declare strtol(s:cstr, end:ptr<mut ptr<const u8>>, base:i32):int
}
declare main() {
    unsafe {
        const p = malloc(8)
        if p as usize == 0 { panic("allocation failed") }
        io.println(strtol(c"42!", p, 10))
        io.println(**p)
        free(p)
    }
}
