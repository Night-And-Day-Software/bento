declare add(a:int, b:int):int {
    return a + b
}

declare test {
    assert(add(2, 3) == 5)
}

declare test "addition works" {
    assert_eq(add(10, 20), 30)
    assert_ne(add(1, 2), 0)
}
