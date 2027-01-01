declare test "state" {
    const seed = 10
    var add = (x:int):int => {
        seed += x
        return seed
    }
    assert_eq(add(2), 12)
    assert_eq(add(3), 15)
    assert_eq(seed, 10)
}
declare test "borrow" {
    var total = 0
    const step = 2
    var tick = [ref mut total, ref step] ():int => {
        total += step
        return total
    }
    assert_eq(tick(), 2)
    assert_eq(tick(), 4)
    assert_eq(total, 4)
}
declare test "owned list" {
    var values:List<int> = [1]
    var append = (x:int):int => {
        values.push(x)
        return values.len()
    }
    assert_eq(append(42), 2)
    assert_eq(append(43), 3)
}
declare test "branch and loop captures" {
    var xs = [1, 2]
    var bump = [ref mut xs] (i:int):int => {
        if i == 0 { xs[i] += 2 } else { xs[i] += 5 }
        return xs[i]
    }
    for i in 0..2 { bump(i) }
    assert_eq(xs[0], 3)
    assert_eq(xs[1], 7)
}
declare test "borrowed expression and last use" {
    var total = 1
    var next = [ref mut total] ():int => increment(ref mut total)
    assert_eq(next(), 2)
    total += 10
    const read = [ref total] ():int => total
    assert_eq(read(), 12)
}
declare increment(value:ref mut int):int {
    value += 1
    return value
}
declare test "replacing borrowed owners" {
    var text = string.new("a")
    var replace = [ref mut text] (value:string):void => { text = value }
    replace("b")
    replace("c")
    assert_eq(text, "c")
}
