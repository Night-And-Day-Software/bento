@bake("../syntax/parser.b")

declare tree(source:string):List<parser.Node> {
    match parser.parse(ref source) {
        case Ok(nodes) { return nodes }
        case Err(problem) { panic(problem.message) }
    }
}

declare test "multiplication binds first and subtraction associates left" {
    const nodes = tree("declare f(){{ return 1 + 2 * 3 - 4 }}")
    const product = nodes.borrow(4)
    assert_eq(product.kind.clone(), "Binary.Star")
    assert_eq(product.first, 2)
    assert_eq(product.start, 24)
    assert_eq(product.end, 29)
    const sum = nodes.borrow(5)
    assert_eq(sum.kind.clone(), "Binary.Plus")
    assert_eq(sum.first, 1)
    const difference = nodes.borrow(7)
    assert_eq(difference.kind.clone(), "Binary.Minus")
    assert_eq(difference.first, 1)
}

declare test "nested type arguments and adjacent assignment" {
    const nodes = tree("declare f(){{ var xs:List<List<int>>=other; return xs[0] >> 1 }}")
    const root = nodes.borrow(nodes.len() - 1)
    assert_eq(root.kind.clone(), "Module")
    assert_eq(root.first, 0)
    const shift = nodes.borrow(nodes.len() - 5)
    assert_eq(shift.kind.clone(), "Binary.Shr")
}

declare test "errors use byte offsets inside interpolated strings" {
    const source = "declare f(){{ return \"é {{x +}}\" }}"
    match parser.parse(ref source) {
        case Ok(_) { panic("accepted incomplete addition") }
        case Err(problem) {
            assert_eq(problem.start, 28)
            assert_eq(problem.end, 29)
            assert_eq(problem.message, "expected expression")
        }
    }
}

declare test "missing brace points at EOF" {
    const source = "declare f(){{"
    match parser.parse(ref source) {
        case Ok(_) { panic("accepted incomplete block") }
        case Err(problem) {
            assert_eq(problem.start, 12)
            assert_eq(problem.end, 12)
        }
    }
}
