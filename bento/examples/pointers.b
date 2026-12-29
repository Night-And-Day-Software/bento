@bake(std.io)

extern "C" {
    declare malloc(bytes: usize) -> ptr<mut i32>
    declare free(p: ptr<mut i32>)
}

declare main() {
    unsafe {
        const data = malloc(8)
        if data as usize == 0 { panic("allocation failed") }
        *data = 20
        *ptr_offset(data, 1) = 22
        const view = data as ptr<const i32>
        io.println(*view + *ptr_offset(view, 1))
        free(data)
    }
}
