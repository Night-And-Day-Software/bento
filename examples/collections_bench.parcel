@bake(std.collections.{Map, Set})
@bake(std.time)
@bake(std.io)

declare measure(size:int) {
    var m = Map<int,int>.new()
    var s = Set<int>.new()
    const start = time.monotonic_ms()
    for i in 0..size { m.insert(i, i); s.insert(i) }
    const built = time.monotonic_ms()
    var hits = 0
    for j in 0..100000 {
        const k = j % size
        if m.contains_key(ref k) && s.contains(ref k) { hits += 1 }
    }
    const end = time.monotonic_ms()
    if hits != 100000 { panic("missing key") }
    io.println("{size} keys per collection, build {built - start} ms, 100000 paired lookups {end - built} ms")
}

declare main() {
    measure(1000)
    measure(10000)
    measure(100000)
}
