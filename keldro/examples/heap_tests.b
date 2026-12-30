declare test "growth and owned elements" {
    var names:List<string> = []
    assert(names.is_empty())
    for i in 0..100 {
        names.push("Keldro")
    }
    assert_eq(names.len(), 100)
    names.set(99, "last")
    const copy = names.get(99)
    match names.pop() {
        case Some(value) { assert_eq(value, "last") }
        case None { panic("missing element") }
    }
    names.clear()
    assert_eq(copy, "last")
    match names.pop() {
        case Some(_) { panic("expected empty list") }
        case None {}
    }
}

declare type Item { name:string; weight:f64; id:i128 }

declare test "deep copy and nested borrows" {
    var items = List<Box<Item>>.new()
    items.push(Box.new(Item { name:"Keldro"; weight:1.25; id:42 }))
    var copy = items.clone()
    const b = copy.borrow_mut(0)
    const item = b.borrow_mut()
    item.name = "Changed"
    assert_eq(item.weight, 1.25)
    assert_eq(item.id, 42 as i128)
    const last = copy.get(0)
    copy.clear()
    const x = last.into_inner()
    assert_eq(x.name, "Changed")
    const original = items.borrow(0)
    const y = original.borrow()
    assert_eq(y.name.clone(), "Keldro")
}

declare test "replace and move" {
    var box = Box.new(7)
    const n = box.borrow_mut()
    n += 2
    assert_eq(box.get(), 9)
    box = Box.new(10)
    var list:List<Box<int>> = [box, Box.new(20)]
    list.set(1, Box.new(30))
    match list.pop() {
        case Some(value) { assert_eq(value.into_inner(), 30) }
        case None { panic("missing box") }
    }
    const moved = list
    assert_eq(moved.len(), 1)
}

declare test "checked subscripts" {
    var values:List<int> = [2, 4, 6]
    const i = 1
    values[i] = 8
    assert_eq(values[1], 8)
    const first = ref mut values[0]
    first += 3
    assert_eq(values[0], 5)
    values[2] = 9
    assert_eq(values[i + 1], 9)
}

declare enum Chain {
    End
    Link(n:int, next:Box<Chain>)
}

declare test "boxed recursive payloads" {
    const end = Chain.End
    const chain = Chain.Link(5, Box.new(end))
    const copy = chain.clone()
    match copy {
        case Link(n, next) {
            assert_eq(n, 5)
            match next.into_inner() {
                case End {}
                case Link(_, _) { panic("unexpected link") }
            }
        }
        case End { panic("missing link") }
    }
}
