@bake(std.io)
extern "C" {
    declare malloc(bytes:usize):ptr<mut i32>
    declare free(data:ptr<mut i32>)
    declare qsort(data:ptr<mut i32>, count:usize, size:usize, compare:usize)
}
declare compare(a:ptr<const i32>, b:ptr<const i32>):i32 {
    unsafe { return *a - *b }
}
declare main() {
    unsafe {
        const data = malloc(12)
        if data as usize == 0 { panic("allocation failed") }
        *data = 6
        *ptr_offset(data, 1) = -4
        *ptr_offset(data, 2) = 2
        qsort(data, 3, 4, c_callback(compare))
        for i in 0..3 { io.println(*ptr_offset(data, i as usize)) }
        free(data)
    }
}
