@bake(std.fmt)
@bake(std.string as strings)

declare type Item { name:string; count:int }

declare test "interpolation reads fields without moving strings" {
    const item = Item { name:"café"; count:3 }
    const label = "{item.name} × {item.count + 1}"
    assert_eq(label, "café × 4")
    assert_eq("{item.name} {item.name}", "café café")
    assert_eq(item.name, "café")
}

declare test "escaped text and Unicode padding" {
    const letter = '界'
    assert_eq("{{{letter:3}}}", "{{  界}}")
    assert_eq("line\n\t\"quoted\"\\", fmt.format("line\n\t\"quoted\"\\"))
    assert_eq(fmt.format("{{}} {} {}", '✓', false), "{{}} ✓ false")
    assert_eq("{'\0'}", "\\0")
    const word = "abc"
    assert_eq("{strings.len(ref word)}", "3")
}

declare test "numeric formats and full integer range" {
    const high:u128 = 340282366920938463463374607431768211455
    const low:i128 = -170141183460469231731687303715884105728
    assert_eq("{high}", "340282366920938463463374607431768211455")
    assert_eq(fmt.to_string(low), "-170141183460469231731687303715884105728")
    assert_eq(fmt.format("{:04} {:x} {:X} {:o} {:b}", -7, 255, 255, 8, 10), "-007 ff FF 10 1010")
    assert_eq("{2.5:.2} {1.25:.1e}", "2.50 1.2e+00")
}

declare next(n:ref mut int):int { n += 1; return n }
declare try_text(x:Option<int>):Option<string> {
    return Some("value {x?}")
}
declare test "evaluation order and early return" {
    var n = 0
    assert_eq("{next(ref mut n)} {next(ref mut n)}", "1 2")
    fmt.format("{}", next(ref mut n))
    assert_eq(n, 3)
    const names:List<string> = ["one", "two"]
    assert_eq("{names[1]}", "two")
    match try_text(none) {
        case None {}
        case Some(_) { panic("expected none") }
    }
}
