@bake(std.io)
extern "C" {
    declare malloc(bytes:usize):ptr<mut i16>
    declare free(p:ptr<mut i16>)
    declare abs(x:i32):i32
}
declare main() {
    unsafe {
        const p = malloc(8)
        if p as usize == 0 { panic("allocation failed") }
        *p = -12
        *ptr_offset(p, 2) = 35
        io.println(*p)
        io.println(*ptr_offset(p, 2))
        io.println(abs(-8))
        free(p)
    }
}
