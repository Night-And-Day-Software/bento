@bake(std.collections)
@bake(std.option)
declare test "map" {
    var m = collections.Map<string,int>.new()
    const k = "abc"
    assert(m.insert("abc", 1))
    assert(!m.insert("abc", 2))
    assert_eq(option.unwrap_or(m.get(ref k), 0), 2)
    assert(m.remove(ref k))
    assert(m.is_empty())
}
declare test "set" {
    var s = collections.Set<int>.new()
    const n = 3
    assert(s.insert(3))
    assert(s.contains(ref n))
    assert(s.remove(ref n))
}

declare test "owned values survive removal and clear" {
    var table = collections.Map<int,string>.new()
    for i in 0..64 { table.insert(i, "item {i}") }
    const first = 0
    const last = 63
    assert(table.remove(ref first))
    assert(!table.remove(ref first))
    assert(!table.contains_key(ref first))
    assert_eq(table.len(), 63)
    const copy = table.get(ref last)
    table.clear()
    assert(table.is_empty())
    assert_eq(option.unwrap_or(copy, ""), "item 63")
}

declare test "set uniqueness by string content" {
    var words = collections.Set<string>.new()
    const word = "Bento"
    assert(words.insert(word.clone()))
    assert(!words.insert("Bento"))
    assert_eq(words.len(), 1)
    words.clear()
    assert(words.is_empty())
    assert(!words.remove(ref word))
}
