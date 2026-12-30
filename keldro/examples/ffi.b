extern "C" {
    declare puts(text: cstr) -> i32
}

declare main() {
    unsafe {
        puts(c"Hello from Keldro")
    }
}
