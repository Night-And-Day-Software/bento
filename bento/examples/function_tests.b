declare twice(x:int):int { return x * 2 }
declare apply(f:fn(int):int, x:int):int { return f(x) }
declare choose(double:boolean, offset:int):fn(int):int {
    if double { return twice }
    const add = (x:int):int => x + offset
    return add
}

declare test "named functions and runtime selection" {
    const f = twice
    assert_eq(f(21), 42)
    assert_eq(apply(twice, 21), 42)
    var g = choose(false, 2)
    assert_eq(g(40), 42)
    g = choose(true, 0)
    assert_eq(g(3), 6)
}
declare test "nested capture and return" {
    const base = 10
    const make = (offset:int):fn(int):int => {
        const add = (x:int):int => x + offset + base
        return add
    }
    const plus = make(2)
    assert_eq(plus(30), 42)
    assert_eq(plus(1), 13)
}
declare test "typed closure and higher order calls" {
    const base = 3
    const add:fn(int):int = (x:int):int => x + base
    assert_eq(apply(add, 39), 42)
    const sub = (x:int):int => x - base
    assert_eq(apply(sub, 45), 42)
}
declare test "nested mutable borrow" {
    var total = 1
    var outer = [ref mut total] (step:int):int => {
        var inner = [ref mut total] ():int => {
            total += step
            return total
        }
        return inner()
    }
    assert_eq(outer(2), 3)
    assert_eq(total, 3)
}
declare test "owned environment" {
    const text = string.new("hello")
    const read:fn():string = ():string => text.clone()
    assert_eq(read(), "hello")
    assert_eq(read(), "hello")
}
declare consume(x:int) {
    if x != 42 { panic("wrong argument") }
}
declare sum(x:int, y:int):int { return x + y }
declare test "void and multiple parameters" {
    const send:fn(int):void = consume
    const add:fn(int,int):int = sum
    send(add(20, 22))
}
declare test "nested shadowing" {
    const x = 99
    const outer = (a:int):int => {
        const inner = (x:int):int => x + a
        return inner(2)
    }
    assert_eq(outer(40), 42)
}
