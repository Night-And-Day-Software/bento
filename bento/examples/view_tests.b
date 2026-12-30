@bake(std.slice)

declare test "slice iteration and captured values" {
    var items:List<int> = [1, 10, 20, 99]
    const middle = slice.view(ref items, 1, 3)
    assert_eq(middle.len(), 2)
    assert_eq(middle.get(1), 20)
    var bias = 6
    const add = (x:int):int => x + bias
    bias = 10
    var cursor = middle.iter()
    var sum = 0
    for item in cursor {
        sum += add(item)
    }
    assert_eq(sum, 42)
    match cursor.next() {
        case Some(_) { panic("iterator restarted") }
        case None {}
    }
    items.push(100)
}

declare test "empty range and early exit" {
    const words:List<string> = ["a", "b", "c"]
    const empty = slice.view(ref words, 2, 2)
    assert_eq(empty.len(), 0)
    var cursor = slice.iter(ref words)
    for word in cursor {
        if word == "a" { continue }
        break
    }
    match cursor.next() {
        case Some(last) { assert_eq(last, "c") }
        case None { panic("iterator advanced too far") }
    }
}

declare test "closure calls" {
    const double = (x:int):int => x * 2
    const message = string.new("hello")
    const read = ():string => message.clone()
    assert_eq(double(21), 42)
    assert_eq(read(), "hello")
    assert_eq(read(), "hello")
}

declare test "exclusive view and temporary iterator" {
    var xs:List<int> = [1, 2, 3]
    var middle = slice.view_mut(ref mut xs, 1, 2)
    middle.set(0, 38)
    assert_eq(middle.get(0), 38)
    var total = 0
    for x in slice.iter(ref xs) { total += x }
    assert_eq(total, 42)
}

declare test "fixed array ranges and exhaustion" {
    var items:[int; 4] = [100, 19, 23, 200]
    const middle = slice.view(ref items, 1, 3)
    assert_eq(middle.len(), 2)
    assert_eq(middle.get(0), 19)
    var cursor = middle.iter()
    var sum = 0
    for item in cursor { sum += item }
    assert_eq(sum, 42)
    match cursor.next() {
        case Some(_) { panic("iterator restarted") }
        case None {}
    }
    items[0] = 0
    const empty = slice.view(ref items, 4, 4)
    assert_eq(empty.len(), 0)
    for item in empty.iter() { panic("empty range yielded an item") }
}

declare test "exclusive array view and full iteration" {
    var items = [1, 2, 3]
    var middle = slice.view_mut(ref mut items, 1, 2)
    middle.set(0, 38)
    assert_eq(middle.get(0), 38)
    var total = 0
    for item in slice.iter(ref items) { total += item }
    assert_eq(total, 42)
}

declare test "array strings survive replacement and iteration" {
    var words = ["first", "second"]
    var view = slice.view_mut(ref mut words, 0, 2)
    const saved = view.get(0)
    view.set(0, "changed")
    assert_eq(saved, "first")
    var cursor = slice.iter(ref words)
    for word in cursor {
        assert_eq(word, "changed")
        break
    }
    match cursor.next() {
        case Some(last) { assert_eq(last, "second") }
        case None { panic("iterator advanced too far") }
    }
    assert_eq(words[0], "changed")
}
