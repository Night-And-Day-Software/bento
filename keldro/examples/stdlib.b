@bake(std.io)
@bake(std.math)
@bake(std.string)
@bake(std.option)
@bake(std.result as results)
@bake(std.test.{assert, assert_eq})

declare main() {
    const left = "Hello, "
    const right = "Keldro"
    const text:string = string.concat(ref left, ref right)
    assert_eq(string.len(ref text), 13)
    io.println(text)
    const maybe:Option<int> = none
    assert(option.is_none(ref maybe))
    io.println(option.unwrap_or(maybe, 42))
    const value:Result<int,string> = Err("missing")
    assert(results.is_err(ref value))
    io.println(results.unwrap_or(value, 7))
    io.println(math.clamp(math.square(4), 1, 10))
    io.println(math.sqrt(2))
}
