@bake("../syntax/lexer.b")

declare checked(source:string):List<lexer.Token> {
    match lexer.lex(ref source) {
        case Ok(items) { return items }
        case Err(_) { panic("unexpected lexical error") }
    }
}

declare test "comments preserve line separators and UTF-8 byte offsets" {
    const items = checked("'é'--[a\nb]--\r\nconst_1;")
    assert_eq(items.len(), 4)
    const ch = items.borrow(0)
    assert_eq(ch.kind.clone(), "Char")
    assert_eq(ch.end, 4)
    const newline = items.borrow(1)
    assert_eq(newline.kind.clone(), "Sep")
    assert_eq(newline.start, 14)
    const name = items.borrow(2)
    assert_eq(name.kind.clone(), "Id")
}

declare test "ranges and exponents use longest complete match" {
    const items = checked("1..=2.3e-4")
    assert_eq(items.len(), 3)
    const first = items.borrow(0)
    const range = items.borrow(1)
    const last = items.borrow(2)
    assert_eq(first.kind.clone(), "Number")
    assert_eq(range.kind.clone(), "Inclusive")
    assert_eq(last.kind.clone(), "Decimal")
    assert_eq(last.end, 10)
}

declare test "unterminated comment points at opener" {
    const source = "x --["
    match lexer.lex(ref source) {
        case Ok(_) { panic("expected lexical error") }
        case Err(problem) {
            assert_eq(problem.kind.clone(), "UnterminatedComment")
            assert_eq(problem.start, 2)
            assert_eq(problem.end, 5)
        }
    }
}
