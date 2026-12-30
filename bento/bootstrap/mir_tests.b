@bake(mir)
@bake(ownership)

declare checked(source:string):List<mir.Op> {
    match ownership.check(ref source) {
        case Ok(graph) { return graph }
        case Err(e) { panic(e.message) }
    }
}

declare test "move precedes initialization and preserves the declaration link" {
    const graph = checked("declare main() {{ const x = \"a\"; const y = x }}")
    var pc = graph.len() - 1
    var root = -1
    var moves = 0
    while pc >= 0 {
        const op = graph.borrow(pc)
        if op.kind == "Init" && root < 0 { root = op.root }
        if op.kind == "Move" {
            assert_eq(op.root, root)
            const after = graph.borrow(op.next)
            assert_eq(after.kind.clone(), "Init")
            assert(after.root != root)
            moves += 1
        }
        pc = op.next
    }
    assert_eq(moves, 1)
}

declare test "loop body branches to break and continue" {
    const graph = checked("declare f(flag:boolean) {{ while flag {{ if flag {{ break }}; continue }} }}")
    var branches = 0
    var back = false
    var exit = false
    for i in 0..graph.len() {
        const op = graph.borrow(i)
        if op.kind == "Branch" {
            assert(op.next >= 0 && op.other >= 0)
            branches += 1
        }
        if op.kind == "Continue" {
            const target = graph.borrow(op.next)
            back = target.kind == "Jump"
        }
        if op.kind == "Break" {
            const target = graph.borrow(op.next)
            exit = target.kind == "Return"
        }
    }
    assert_eq(branches, 2)
    assert(back && exit)
}

declare test "diagnostic selects the moved use after a multibyte literal" {
    const source = "declare main() {{ const x = \"界\"; const y = x; const z = x }}"
    match ownership.check(ref source) {
        case Ok(_) { panic("accepted use after move") }
        case Err(e) {
            assert_eq(e.message, "use of moved value")
            assert_eq(e.start, 57)
            assert_eq(e.end, 58)
        }
    }
}

declare test "transitive bounds permit shortening through an intermediate lifetime" {
    checked("declare f<@a:@b,@b:@c,@c>(a:ref @a int,c:ref @c int):ref @c int {{ return a }}")
}

declare test "an unrelated input cannot supply a returned borrow" {
    const source = "declare f<@a,@b>(x:ref @a int,y:ref @b int):ref @b int {{ return x }}"
    match ownership.check(ref source) {
        case Ok(_) { panic("accepted unrelated lifetime") }
        case Err(e) { assert_eq(e.message, "result violates input lifetime") }
    }
}

declare test "borrowed sibling expires independently after a record copy" {
    checked("declare type Pair<@a,@b> {{ a:ref @a int; b:ref @b int }}\ndeclare main() {{ var x = 1; var y = 2; const p = Pair {{ a:ref x; b:ref y }}; const q = p; x = 3; const n = q.b }}")
}
