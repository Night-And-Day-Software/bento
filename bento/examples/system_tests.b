@bake(std.env)
@bake(std.time)
@bake(std.process)
@bake(std.result)
@bake(std.option)
@bake(std.fs)

declare test "environment and working directory" {
    const empty = ""
    const missing = env.get(ref empty)
    assert(option.is_none(ref missing))
    const dir = result.unwrap_or(env.current_dir(), "")
    assert(fs.exists(ref dir))
}
declare test "process identity" {
    assert(process.id() > 0)
    assert(process.parent_id() >= 0)
}
declare test "real and elapsed time" {
    assert(time.unix_ms() > 0)
    const start = time.monotonic_ms()
    assert(!time.sleep_ms(-1))
    assert(time.sleep_ms(2))
    assert(time.monotonic_ms() - start >= 2)
}
