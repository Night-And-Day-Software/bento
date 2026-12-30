@bake("../syntax/ast.b")
@bake("../semantic/semantic.b")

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

declare test "recursive specializations share a target only for identical arguments" {
    const module = checked("declare repeat<T>(x:T,n:int):T {{ if n == 0 {{ return x }}; return repeat<T>(x,n-1) }}\ndeclare main() {{ const a = repeat(1,2); const b = repeat<int>(2,1); const c = repeat<string>(\"ok\",1) }}")
    var ints = 0
    var strings = 0
    var int_id = -1
    var string_id = -1
    for i in 0..module.nodes.len() {
        const n = module.nodes.borrow(i)
        if n.kind != "Call" || module.targets.get(i) < 0 { continue }
        const id = module.targets.get(i)
        const target = module.nodes.borrow(id)
        assert_eq(target.kind.clone(), "Function")
        if module.types.get(i) == "int" {
            if int_id < 0 { int_id = id }
            assert_eq(int_id, id)
            assert_eq(target.text.clone(), "repeat<int>")
            ints += 1
        } else {
            if string_id < 0 { string_id = id }
            assert_eq(string_id, id)
            assert_eq(target.text.clone(), "repeat<string>")
            strings += 1
        }
    }
    assert_eq(ints, 3)
    assert_eq(strings, 2)
    assert(int_id != string_id)
}

declare test "trait dispatch resolves each specialized receiver to its own method" {
    const module = checked("declare trait Read {{ declare read(ref self):int }}\nstruct A {{ pub x:int }}\nstruct B {{ pub x:int }}\nimpl Read for A {{ declare read(ref self):int {{ return self.x }} }}\nimpl Read for B {{ declare read(ref self):int {{ return self.x }} }}\ndeclare use<T:Read>(x:ref T):int {{ return x.read() }}\ndeclare main() {{ const a = A {{x:1}}; const b = B {{x:2}}; const m = use(ref a); const n = use(ref b) }}")
    var calls = 0
    var last = -1
    for i in 0..module.nodes.len() {
        const n = module.nodes.borrow(i)
        const id = module.targets.get(i)
        if n.kind != "Call" || id < 0 { continue }
        const target = module.nodes.borrow(id)
        if target.kind != "Method" { continue }
        assert(last != id)
        assert_eq(target.text.clone(), "read")
        last = id
        calls += 1
    }
    assert_eq(calls, 2)
}

declare test "transitive captures link to the nearest environment" {
    const m = checked("declare main() {{ const x = 1; const outer = ():int => {{ const inner = ():int => x; return inner() }}; outer() }}")
    assert_eq(m.captures.len(), 2)
    const outer = m.captures.get(0)
    const inner = m.captures.get(1)
    assert_eq(m.targets.get(inner), outer)
    const source = m.nodes.borrow(m.targets.get(outer))
    assert_eq(source.text.clone(), "x")
    const slot = m.nodes.borrow(inner)
    assert_eq(slot.end - slot.start, 1)
}

declare test "dispatch targets are unique per signature and body" {
    const m = checked("declare one():int {{ return 1 }}\ndeclare main() {{ var f:fn mut():int = one; f = one; const x = 2; const g = ():int => x; f = g; f() }}")
    assert_eq(m.dispatch.len(), 2)
    const first = m.dispatch.borrow(0)
    const second = m.dispatch.borrow(1)
    assert_eq(first.signature.clone(), second.signature.clone())
    const named = m.nodes.borrow(first.body)
    const closure = m.nodes.borrow(second.body)
    assert_eq(named.kind.clone(), "Function")
    assert_eq(closure.kind.clone(), "Closure")
}

declare test "foreign names and callbacks retain declaration links" {
    const m = checked("extern \"C\" {{ declare invoke(cb:usize):i32 }}\ndeclare inc(x:i32):i32 {{ return x + 1 }}\ndeclare main() {{ unsafe {{ const n = invoke(c_callback(inc)) }} }}")
    var count = 0
    for j in 0..m.nodes.len() {
        const node = m.nodes.borrow(j)
        if node.kind != "Call" { continue }
        const target = m.nodes.borrow(m.targets.get(j))
        if target.kind == "Foreign" {
            assert_eq(target.text.clone(), "invoke")
            assert_eq(m.types.get(j), "i32")
        } else {
            assert_eq(target.text.clone(), "inc")
            assert_eq(m.types.get(j), "usize")
        }
        count += 1
    }
    assert_eq(count, 2)
}

declare test "unsafe scope ends at the closing brace and diagnostics use byte offsets" {
    const source = "declare main() {{ const p = c\"é\"; unsafe {{ const x = *p }}; const y = *p }}"
    match semantic.check(ref source) {
        case Ok(_) { panic("accepted unguarded pointer load") }
        case Err(e) {
            assert_eq(e.message, "raw pointer access requires an unsafe block")
            assert_eq(e.start, 69)
            assert_eq(e.end, 71)
        }
    }
}

declare test "only breaks targeting the outer loop permit fallthrough" {
    checked("declare f():int {{ loop {{ loop {{ break }}; return 1 }} }}")
    const source = "declare f():int {{ loop {{ break }} }}"
    match semantic.check(ref source) {
        case Ok(_) { panic("accepted missing return") }
        case Err(e) { assert_eq(e.message, "missing return on some path") }
    }
}
