@bake(ast)
@bake(semantic)

declare checked(source:string):semantic.Module {
    match semantic.check(ref source) {
        case Ok(module) { return module }
        case Err(problem) { panic(problem.message) }
    }
}

declare test "lowering removes grouping and retains operand order" {
    const source = "declare f():int {{ return (7 - 2) * 3 }}"
    match ast.lower(ref source) {
        case Err(problem) { panic(problem.message) }
        case Ok(nodes) {
            const product = nodes.borrow(6)
            assert_eq(product.kind.clone(), "Binary.Star")
            const left = nodes.borrow(product.children.get(0))
            const right = nodes.borrow(product.children.get(1))
            assert_eq(left.kind.clone(), "Binary.Minus")
            assert_eq(right.text.clone(), "3")
            assert_eq(left.start, 26)
            assert_eq(left.end, 31)
        }
    }
}

declare test "call links forward and arguments resolve in their own scope" {
    const module = checked("declare main() {{ const x = 4; const y = twice(x) }}\ndeclare twice(x:int):int {{ return x * 2 }}")
    var uses = 0
    var calls = 0
    for i in 0..module.nodes.len() {
        const node = module.nodes.borrow(i)
        if node.kind == "Call" {
            const target = module.targets.get(i)
            assert(target > i)
            const function = module.nodes.borrow(target)
            assert_eq(function.text.clone(), "twice")
            assert_eq(module.types.get(i), "int")
            calls += 1
        }
        if node.kind == "Id" && node.text == "x" {
            const decl = module.nodes.borrow(module.targets.get(i))
            if uses < 2 { assert_eq(decl.kind.clone(), "Const") } else { assert_eq(decl.kind.clone(), "Parameter") }
            uses += 1
        }
    }
    assert_eq(uses, 4)
    assert_eq(calls, 1)
}

declare test "field selections resolve to members" {
    const module = checked("struct Point {{ x:int }}\ndeclare main() {{ const p = Point {{ x:1 }}; const n = p.x }}")
    var fields = 0
    for i in 0..module.nodes.len() {
        const node = module.nodes.borrow(i)
        if node.kind == "Field" {
            const decl = module.nodes.borrow(module.targets.get(i))
            assert_eq(decl.kind.clone(), "Member")
            assert_eq(decl.text.clone(), "x")
            assert_eq(module.types.get(i), "int")
            fields += 1
        }
    }
    assert_eq(fields, 1)
}

declare test "name errors point to UTF-8 byte offsets" {
    const source = "declare main() {{ const s = \"é\"; const x = missing }}"
    match semantic.check(ref source) {
        case Ok(_) { panic("accepted missing binding") }
        case Err(problem) {
            assert_eq(problem.message, "unknown binding 'missing'")
            assert_eq(problem.start, 43)
            assert_eq(problem.end, 50)
        }
    }
}
