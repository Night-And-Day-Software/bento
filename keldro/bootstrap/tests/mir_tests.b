@bake("../mir/destruction.b")
@bake("../semantic/semantic.b")
@bake("../mir/mir.b")
@bake("../mir/ownership.b")

declare checked(source:string):List<mir.Op> {
    match ownership.check(ref source) {
        case Ok(graph) { return graph }
        case Err(e) { panic(e.message) }
    }
}

declare test "move precedes initialization and preserves the declaration link" {
    const graph = checked("declare main() {{ const x = \"a\"; const y = x }}")
    var pc = -1
    for i in 0..graph.len() {
        const entry = graph.borrow(i)
        if entry.kind == "Entry" { pc = i }
    }
    assert(pc >= 0)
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

declare rejects(source:string, reason:string) {
    match ownership.check(ref source) {
        case Ok(_) { panic("unexpectedly accepted {source}") }
        case Err(e) { if e.message != reason { panic("expected {reason}, got {e.message}") } }
    }
}

declare test "nested option and result payloads retain their loans" {
    rejects("declare main() {{ var x = 1; const a:Option<Result<ref int,string>> = Some(Ok(ref x)); match a {{ case Some(b) {{ match b {{ case Ok(y) {{ x = 3; const z = y }} case Err(e) {{}} }} }} case None {{}} }} }}", "conflicting borrow")
    checked("declare main() {{ var x = 1; const a:Option<ref int> = Some(ref x); match a {{ case Some(y) {{ const z = y; x = 2 }} case None {{}} }} }}")
}

declare test "named payload lifetimes survive propagation and calls" {
    const wrap = "declare wrap<@a>(x:ref @a int):Option<ref @a int> {{ return Some(ref x) }}\n"
    const pass = "declare pass<@a>(x:ref @a int):Option<ref @a int> {{ const y = wrap(ref x)?; return Some(ref y) }}\n"
    rejects("{wrap}{pass}declare main() {{ var x = 1; const p = pass(ref x); x = 2; match p {{ case Some(y) {{ const n = y }} case None {{}} }} }}", "conflicting borrow")
    rejects("declare bad(x:ref int):Option<ref int> {{ const y = 2; return Some(ref y) }}", "escaping local reference")
    rejects("declare bad<@a,@b>(x:ref @a int,y:ref @b int):Result<int,ref @b int> {{ return Err(ref x) }}", "result violates input lifetime")
}

declare test "box and list replacement release stored loans but not extracted copies" {
    checked("declare main() {{ var x = 1; var a:List<ref int> = [ref x]; a.clear(); x = 2; const n = a.len() }}")
    checked("declare main() {{ var x = 1; const y = 2; var b = Box.new(ref x); b.set(ref y); x = 3; const n = b.get() }}")
    rejects("declare main() {{ var x = 1; var a = List<ref int>.new(); a.push(ref x); const y = a.get(0); a.clear(); x = 2; const n = y }}", "conflicting borrow")
    rejects("declare main() {{ var x = 1; const a = Box.new(ref x); const y = a.into_inner(); x = 3; const n = y }}", "conflicting borrow")
}

declare test "payload modes are part of container types" {
    rejects("declare main() {{ const x = 1; const p:Option<ref int> = Some(x) }}", "container payload reference mode mismatch")
    rejects("declare main() {{ var x = 1; const p:Option<ref mut int> = Some(ref mut x); const q = p.clone() }}", "cannot clone exclusive payload")
}

declare test "an existing reference survives packaging and generic forwarding" {
    const pass = "declare pass<T>(x:T):T {{ return x }}\n"
    rejects("{pass}declare main() {{ var x = 1; const r = ref x; const p:Option<ref int> = Some(r); const q = pass(p); x = 2; match q {{ case Some(y) {{ const z = y }} case None {{}} }} }}", "conflicting borrow")
}

declare test "nested environments have separate entries and exclusive calls" {
    const graph = checked("declare main() {{ var x = 1; var outer = [ref mut x] ():int => {{ var inner = [ref mut x] ():int => {{ x += 1; return x }}; return inner() }}; outer(); x = 3 }}")
    var entries = 0
    var calls = 0
    var closures = 0
    for j in 0..graph.len() {
        const op = graph.borrow(j)
        if op.kind == "Entry" { entries += 1 }
        if op.kind == "Closure" { closures += 1 }
        if op.kind == "Dispatch" { calls += 1 }
    }
    assert_eq(entries, 3)
    assert_eq(closures, 2)
    assert_eq(calls, 2)
}

declare test "closure loans follow aliases and returned references" {
    rejects("declare main() {{ var x = 1; const f = [ref x] ():ref int => ref x; const r = f(); x = 2; const y = r }}", "conflicting borrow")
    checked("declare main() {{ var x = 1; const f = [ref x] ():ref int => ref x; const r = f(); const y = r; x = 2 }}")
    rejects("declare main() {{ var x = 1; var f = [ref mut x] ():int => x; var g = f; x = 3; g() }}", "conflicting borrow")
    rejects("declare main() {{ const f = ():ref int => {{ const x = 1; return ref x }}; const a = f() }}", "escaping local reference")
}

declare test "owned captures move at construction and cannot leave a receiver" {
    rejects("declare main() {{ const s = \"a\"; const f = ():string => s.clone(); const t = s }}", "use of moved value")
    rejects("declare main() {{ const s = \"a\"; const f = ():string => s; f() }}", "cannot move through a reference")
    rejects("declare main() {{ const s = \"a\"; const f:fn():string = ():string => s.clone(); const g = f; f() }}", "use of moved value")
}

declare test "raw store evaluates its address once and leaves the pointer live" {
    const graph = checked("declare extern \"C\" data():ptr<mut i32>\ndeclare main() {{ unsafe {{ const p = data(); *ptr_offset(p, 1) = 42; const x = *p }} }}")
    var calls = 0
    var offsets = 0
    var loads = 0
    var stores = 0
    for i in 0..graph.len() {
        const op = graph.borrow(i)
        if op.kind == "ForeignCall" { calls += 1 }
        if op.kind == "Offset" { offsets += 1 }
        if op.kind == "RawLoad" { loads += 1 }
        if op.kind == "RawStore" { stores += 1 }
        assert(op.kind != "Move" && op.kind != "Write")
    }
    assert_eq(calls, 1)
    assert_eq(offsets, 1)
    assert_eq(loads, 1)
    assert_eq(stores, 1)
}

declare test "unsafe does not suspend ordinary ownership or loan checks" {
    rejects("declare main() {{ const s = \"s\"; unsafe {{ const t = s }}; const u = s }}", "use of moved value")
    rejects("declare main() {{ var x = 0; const r = ref x; unsafe {{ x = 1 }}; const y = r }}", "conflicting borrow")
}

declare test "pointer permissions apply separately at each level" {
    checked("declare main() {{ unsafe {{ const p = 0 as usize as ptr<mut cstr>; *p = c\"abc\"; const x:u8 = **p }} }}")
    rejects("declare main() {{ unsafe {{ const p = 0 as usize as ptr<mut cstr>; **p = 0 }} }}", "cannot write through a const pointer")
    rejects("declare main() {{ unsafe {{ const p = 0 as usize as ptr<const ptr<mut u8>>; *p = 0 as usize as ptr<mut u8> }} }}", "cannot write through a const pointer")
}

declare test "borrowed matches preserve ownership of string payloads" {
    checked("declare show(r:ref Result<string,string>):string {{ match r {{ case Ok(x) {{ return x.clone() }}; case Err(_) {{ return \"\" }} }} }}")
    rejects("declare show(r:ref Result<string,string>):string {{ match r {{ case Ok(x) {{ return x }}; case Err(_) {{ return \"\" }} }} }}", "cannot move through a reference")
    rejects("declare main() {{ var o:Option<string> = Some(\"s\"); const r = ref o; match r {{ case Some(x) {{ o = None; const y = x.clone() }}; case None {{}} }} }}", "conflicting borrow")
}

declare test "copying scalar fields and formatting strings end receiver loans" {
    checked("struct Item {{ pub n:int; pub text:string }}\ndeclare read():Result<int,string> {{ const a:List<Item> = [Item {{ n:1; text:\"a\" }}]; const x = a.borrow(0); if x.n == 0 {{ return Err(\"{{x.text}}\") }}; return Ok(x.n) }}")
}

declare test "destructors are private exclusive class methods" {
    const item = "declare class Item {{ pub id:int; declare drop(ref mut self) {{}} }}\n"
    const reason = "expected declare drop(ref mut self)"
    checked("{item}declare main() {{ const x = Item {{ id:1 }}; const y = x }}")
    rejects("{item}declare main() {{ var x = Item {{ id:1 }}; x.drop() }}", "cannot call destructor explicitly")
    rejects("{item}declare main() {{ const x = Item {{ id:1 }}; const y = x; const z = x }}", "use of moved value")
    rejects("declare class Bad {{ pub id:int; declare drop(ref self) {{}} }}", reason.clone())
    rejects("declare class Bad {{ pub id:int; declare pub drop(ref mut self) {{}} }}", reason.clone())
    rejects("declare struct Bad {{ pub id:int; declare drop(ref mut self) {{}} }}", reason)
}

declare test "replacement and return guard live owners in reverse order" {
    const graph = checked("declare f():string {{ var x = \"a\"; const y = \"b\"; x = \"c\"; return y }}")
    var pc = -1
    for i in 0..graph.len() {
        const op = graph.borrow(i)
        if op.kind == "Entry" { pc = op.next }
    }
    var roots = List<int>.new()
    var guards = List<int>.new()
    while pc >= 0 {
        const op = graph.borrow(pc)
        if op.kind == "Init" { roots.push(op.root) }
        if op.kind == "DropLive" { guards.push(op.root) }
        pc = op.next
    }
    assert_eq(guards.len(), 3)
    assert_eq(guards.get(0), roots.get(0))
    assert_eq(guards.get(1), roots.get(1))
    assert_eq(guards.get(2), roots.get(0))
}

declare test "custom cleanup requires intact owned fields" {
    rejects("declare class Item {{ pub name:string; declare drop(ref mut self) {{}} }}\ndeclare main() {{ const x = Item {{ name:\"test\" }}; const y = x.name }}", "partial move from class with destructor")
    rejects("declare class Item {{ pub n:ref int; declare drop(ref mut self) {{}} }}", "custom destructors require owned fields")
    checked("declare class Plain {{ pub id:int }}\ndeclare main() {{ const a = Plain {{ id:1 }}; const b = a; const c = a }}")
}

declare test "uninitialized storage starts empty and discarded calls drop their result" {
    const graph = checked("declare make():string {{ return \"made\" }}\ndeclare main() {{ var x:string; make(); x = make() }}")
    var reserved = 0
    var discarded = 0
    for pc in 0..graph.len() {
        const op = graph.borrow(pc)
        if op.kind == "Reserve" { reserved += 1 }
        if op.kind == "DropTemp" { discarded += 1 }
    }
    assert_eq(reserved, 1)
    assert_eq(discarded, 1)
}

declare test "destructors precede reverse fields and only active payloads participate" {
    const source = "declare class Pair {{ pub a:string; pub b:string; declare drop(ref mut self) {{}} }}\ndeclare enum Choice {{ Text(value:string); Empty }}"
    match semantic.check(ref source) {
        case Err(e) { panic(e.message) }
        case Ok(m) {
            const pair = destruction.plan(ref m, "Pair", "")
            assert_eq(pair.len(), 3)
            const first = pair.borrow(0)
            assert_eq(first.kind.clone(), "CallDrop")
            assert(first.target >= 0)
            const second = pair.borrow(1)
            assert_eq(second.name.clone(), "b")
            const last = pair.borrow(2)
            assert_eq(last.name.clone(), "a")
            const empty = destruction.plan(ref m, "Choice", "Empty")
            assert_eq(empty.len(), 0)
            const text = destruction.plan(ref m, "Choice", "Text")
            assert_eq(text.len(), 1)
            const payload = text.borrow(0)
            assert_eq(payload.ty.clone(), "string")
        }
    }
}

declare test "fixed arrays and tuple cleanup preserve element type and order" {
    const source = "declare main() {{}}"
    match semantic.check(ref source) {
        case Err(e) { panic(e.message) }
        case Ok(m) {
            const array = destruction.plan(ref m, "[string;4]", "")
            const each = array.borrow(0)
            assert_eq(each.name.clone(), "4")
            assert_eq(each.ty.clone(), "string")
            const tuple = destruction.plan(ref m, "(string,ref string,Box<int>)", "")
            assert_eq(tuple.len(), 2)
            const first = tuple.borrow(0)
            assert_eq(first.name.clone(), "2")
            const last = tuple.borrow(1)
            assert_eq(last.name.clone(), "0")
        }
    }
}

declare test "field initialization intersects continuing paths" {
    const prefix = "declare type Pair {{ a:string; b:string }}\ndeclare f(flag:boolean) {{ var p:Pair; "
    checked("{prefix}p.a = \"a\"; const x = p.a }}")
    checked("{prefix}if flag {{ p.a = \"a\" }} else {{ p.a = \"z\" }}; p.b = \"b\"; const x = p }}")
    checked("{prefix}if flag {{ return }} else {{ p.a = \"a\" }}; const x = p.a }}")
    rejects("{prefix}p.a = \"a\"; const x = p.b }}", "uninitialized binding 'p'")
    rejects("{prefix}if flag {{ p.a = \"a\" }}; const x = p.a }}", "uninitialized binding 'p'")
    rejects("{prefix}while flag {{ p.a = \"a\"; break }}; const x = p.a }}", "uninitialized binding 'p'")
}

declare test "nested field joins retain only initialized subtrees" {
    const prefix = "declare type Pair {{ a:string; ab:string }}\ndeclare type Outer {{ left:Pair; right:string }}\ndeclare f(flag:boolean) {{ var p:Outer; "
    const pair = "Pair {{ a:\"a\"; ab:\"b\" }}"
    checked("{prefix}if flag {{ p.left = {pair} }} else {{ p.left.a = \"a\" }}; p.left.ab = \"b\"; p.right = \"r\"; const z = p }}")
    checked("{prefix}if flag {{ p.left.a = \"a\" }} else {{ p = Outer {{ left:{pair}; right:\"r\" }} }}; const z = p.left.a }}")
    rejects("{prefix}p.left.a = \"a\"; const z = p.left.ab }}", "uninitialized binding 'p'")
    rejects("{prefix}if flag {{ p.left = {pair} }} else {{ p.left.a = \"a\" }}; const z = p.left }}", "uninitialized binding 'p'")
}

declare test "closure destruction visits owned captures and skips borrowed slots" {
    const source = "declare main() {{ const a = \"a\"; const b = \"b\"; const f = [ref b] ():string => {{ const c = b.clone(); return a.clone() }}; f() }}"
    match semantic.check(ref source) {
        case Err(e) { panic(e.message) }
        case Ok(m) {
            assert_eq(m.captures.len(), 2)
            const slot = m.nodes.borrow(m.captures.get(0))
            const env = m.types.get(slot.children.get(0))
            const actions = destruction.plan(ref m, env, "")
            assert_eq(actions.len(), 1)
            const owned = actions.borrow(0)
            assert_eq(owned.kind.clone(), "Capture")
            assert_eq(owned.name.clone(), "a")
        }
    }
}

declare test "a nested destructor protects its fields but allows whole transfer" {
    const prefix = "declare class Item {{ pub name:string; declare drop(ref mut self) {{}} }}\ndeclare type Wrapper {{ item:Item }}\ndeclare main() {{ const w = Wrapper {{ item:Item {{ name:\"name\" }} }}; "
    checked("{prefix}const x = w.item }}")
    rejects("{prefix}const x = w.item.name }}", "partial move from class with destructor")
}

declare test "only a selected match arm initializes its owned payload" {
    const graph = checked("declare consume(v:Option<string>) {{ match v {{ case Some(s) {{ const n = s.clone() }}; case None {{}} }} }}")
    var selected = 0
    for i in 0..graph.len() {
        const arm = graph.borrow(i)
        if arm.kind != "Case" || arm.holder < 0 { continue }
        const start = graph.borrow(arm.next)
        assert_eq(start.kind.clone(), "Init")
        assert_eq(start.root, arm.holder)
        var pc = start.next
        while pc >= 0 {
            const step = graph.borrow(pc)
            if step.kind == "DropLive" && step.root == arm.holder { selected += 1 }
            pc = step.next
        }
    }
    assert_eq(selected, 1)
}

declare test "postcondition failure discards the candidate before fallback" {
    const graph = checked("declare choose():string {{ proof {{ result != \"bad\" }} incorrect {{ return \"fallback\" }}; return \"bad\" }}")
    var candidates = 0
    var discarded = 0
    for i in 0..graph.len() {
        const op = graph.borrow(i)
        if op.kind == "Candidate" { candidates += 1 }
        if op.kind == "Contract" {
            const failure = graph.borrow(op.other)
            assert_eq(failure.kind.clone(), "DropTemp")
            discarded += 1
        }
    }
    assert_eq(candidates, 1)
    assert_eq(discarded, 1)
}
