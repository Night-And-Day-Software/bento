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
    const word = "Keldro"
    assert(words.insert(word.clone()))
    assert(!words.insert("Keldro"))
    assert_eq(words.len(), 1)
    words.clear()
    assert(words.is_empty())
    assert(!words.remove(ref word))
}

declare test "iteration and mutable values" {
    var m = collections.Map<int,int>.new()
    var s = collections.Set<int>.new()
    for i in 0..100 { m.insert(i, i); s.insert(i) }
    for value in m.values_mut() { value *= 2 }
    var sum = 0
    for e in m.entries() { assert_eq(e.value, e.key * 2); sum += e.key }
    assert_eq(sum, 4950)
    for k in m.keys() { sum -= k }
    for v in m.values() { sum += v }
    for n in s.iter() { sum -= n * 2 }
    assert_eq(sum, 0)
}

declare test "collisions survive growth, swap removal and reuse" {
    var m = collections.Map<string,int>.new()
    -- The two prefixes have the same polynomial hash.
    for i in 0..128 {
        assert(m.insert("Aa{i}", i))
        assert(m.insert("B@{i}", i + 1))
    }
    for i in 0..128 {
        const key = "Aa{i}"
        assert(m.remove(ref key))
        assert(!m.remove(ref key))
    }
    for i in 0..128 {
        const key = "B@{i}"
        assert_eq(option.unwrap_or(m.get(ref key), 0), i + 1)
        assert(!m.insert(key, i))
    }
    m.clear()
    assert(m.insert("new", 12))
    assert_eq(m.len(), 1)
}

declare test "equal numeric keys share a bucket" {
    var s = collections.Set<number>.new()
    assert(s.insert(0.0))
    assert(!s.insert(-0.0))
    var wide = collections.Set<u128>.new()
    const high:u128 = 18446744073709551616
    assert(wide.insert(high))
    assert(wide.insert(0))
    assert(wide.contains(ref high))
}
