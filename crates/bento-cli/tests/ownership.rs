use std::{
    fs,
    process::{Command, Output},
};

fn invoke(action: &str, source: &str) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("audit.b");
    fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_bento"))
        .arg(action)
        .arg(&path)
        .output()
        .unwrap();
    if !output.status.success() {
        assert_eq!(output.status.code(), Some(1), "{source}: {output:?}");
        assert!(
            !path.with_extension("").exists(),
            "rejected build emitted executable"
        );
    }
    output
}
fn rejects(source: &str, message: &str) {
    for action in ["check", "build"] {
        let result = invoke(action, source);
        let err = String::from_utf8_lossy(&result.stderr);
        assert!(
            !result.status.success() && err.contains(message) && !err.contains("internal MIR"),
            "{action}: {source}: {err}"
        );
    }
}
fn runs(source: &str, expected: &str) {
    let result = invoke("run", source);
    assert!(
        result.status.success(),
        "{source}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, expected.as_bytes(), "{source}");
}

#[test]
fn explicit_moves_and_implicit_copies() {
    runs(
        r#"@bake(std.io)
declare read(n:ref int):int { return n }
declare main() {
    var n = 7
    const saved = n
    const transferred = move n
    n = 9
    io.println(saved + transferred + read(ref n))
    io.println(n)
}"#,
        "23\n9\n",
    );
    for tail in ["const y = x", "x += 1", "read(ref x)", "const z = move x"] {
        rejects(
            &format!(
                "declare read(x:ref int) {{}}\ndeclare main() {{ var x = 1; const y0 = move x; {tail} }}"
            ),
            "use of moved binding 'x'",
        );
    }
    for kind in ["ref", "ref mut"] {
        rejects(
            &format!("declare bad(x:{kind} int):int {{ return move x }}\ndeclare main() {{}}"),
            "cannot move out of borrowed",
        );
    }
}

#[test]
fn all_pairs_of_string_arguments() {
    // Enumerate ordered pairs. Only shared/shared permits the same binding.
    let modes = [
        ("string", ""),
        ("ref string", "ref "),
        ("ref mut string", "ref mut "),
    ];
    for (a, pa) in modes {
        for (b, pb) in modes {
            let source = |second: &str| {
                format!(
                    r#"@bake(std.io)
declare pair(a:{a},b:{b}) {{ io.println(a); io.println(b) }}
declare main() {{ var x = "X"; var y = "Y"; pair({pa}x,{pb}{second}) }}"#
                )
            };
            runs(&source("y"), "X\nY\n");
            if a == "ref string" && a == b {
                runs(&source("x"), "X\nX\n");
            } else {
                rejects(
                    &source("x"),
                    if pa.is_empty() {
                        "use of moved"
                    } else {
                        "conflicting access"
                    },
                );
            }
        }
    }
}

#[test]
fn nested_loan_boundaries() {
    let src = |body: &str| {
        format!(
            r#"@bake(std.io)
declare edit(x:ref mut string):int {{ x = "after"; return 1 }}
declare size(x:ref string):int {{ return 2 }}
declare pair(a:ref string,n:int,b:ref mut string) {{ b = a.clone() }}
declare show(n:int,x:ref string) {{ io.println(x) }}
declare main() {{ var x = "before"; var y = "other"; {body} }}"#
        )
    };
    runs(
        &src("show(edit(ref mut x),ref x); pair(ref x,size(ref x),ref mut y); io.println(y)"),
        "after\nafter\n",
    );
    rejects(
        &src("pair(ref x,edit(ref mut x),ref mut y)"),
        "conflicting access",
    );
    rejects(
        &src("pair(ref x,size(ref y),ref mut x)"),
        "conflicting access",
    );
    rejects(&src("const moved = x; edit(ref mut x)"), "use of moved");
    rejects(&src("const moved = x; x = x.clone()"), "use of moved");
}

#[test]
fn borrowed_mutation_and_escape() {
    for (f, err) in [
        (
            "declare f(x:ref string) { x = \"bad\" }",
            "immutable binding",
        ),
        (
            "declare f(x:ref string) { edit(ref mut x) }",
            "mutably borrow immutable",
        ),
        (
            "declare f(x:ref mut string) { consume(x) }",
            "cannot move out of borrowed",
        ),
        (
            "declare f(x:ref string):string { return move x }",
            "cannot move out of borrowed",
        ),
        (
            "declare f():string { const s = \"x\"; return ref s }",
            "expected owned value",
        ),
        (
            "declare f():int { var n = 0; return ref mut n }",
            "expected owned value",
        ),
    ] {
        rejects(
            &format!(
                "declare edit(x:ref mut string) {{}}\ndeclare consume(x:string) {{}}\n{f}\ndeclare main() {{}}"
            ),
            err,
        );
    }
    runs(
        r#"@bake(std.io)
declare copy(x:ref string):string { return x.clone() }
declare main() { var x = "old"; const y = copy(ref x); x = "new"; io.println(y); io.println(x) }"#,
        "old\nnew\n",
    );
}

#[test]
fn commented_transfers_have_no_effect() {
    runs(
        r#"@bake(std.io)
declare main() {
    var x = "original"
    --[
    x = "replacement"
    -- ]--
    --[ const y = move x ]--
    io.println(x)
}"#,
        "original\n",
    );
    rejects(
        "declare main() {} --[ missing close",
        "unterminated multiline comment",
    );
}

#[test]
fn high_arity_mutation_and_return() {
    runs(
        r#"@bake(std.io)
declare exchange(a:int,b:int,c:int,d:int,e:int,f:int,g:int,h:int,x:ref mut string,y:string):string {
    const old = x.clone()
    x = y
    io.println(a+b+c+d+e+f+g+h)
    return old
}
declare main() {
    var x = "old"
    io.println(exchange(1,2,3,4,5,6,7,8,ref mut x,"new"))
    io.println(x)
}"#,
        "36\nold\nnew\n",
    );
}

fn ownership_pair(output: &str, diagnostic: &str, good: &str, bad: &str) {
    runs(good, output);
    rejects(bad, diagnostic);
}

#[test]
fn joins_and_loop_back_edges() {
    let branch = |otherwise: &str| {
        format!(
            r#"@bake(std.io)
declare f(n:int) {{
    var s = "first"
    if n == 0 {{ const taken = s; s = "restored" }} else {{ {otherwise} }}
    io.println(s)
}}
declare main() {{ f(0); f(1) }}"#
        )
    };
    ownership_pair(
        "restored\nfirst\n",
        "use of moved",
        &branch("const t = s; s = t"),
        &branch("const t = s"),
    );
    let loop_body = |step: &str| {
        format!(
            r#"@bake(std.io)
declare main() {{
    var s = "first"
    for i in 0..2 {{ const t = s; io.println(t); {step} }}
}}"#
        )
    };
    ownership_pair(
        "first\nfirst\n",
        "use of moved",
        &loop_body("s = t"),
        &loop_body("io.println(t)"),
    );
    let zero = |step: &str| {
        format!(
            r#"@bake(std.io)
declare f(n:int) {{
    var s = "first"
    while n == 1 {{ const t = s; {step}; break }}
    io.println(s)
}}
declare main() {{ f(0); f(1) }}"#
        )
    };
    ownership_pair(
        "first\nfirst\n",
        "use of moved",
        &zero("s = t"),
        &zero("io.println(t)"),
    );
}

#[test]
fn partial_moves_and_field_reinitialization() {
    let pair = |body: &str| {
        format!(
            r#"@bake(std.io)
declare type Pair {{ a:string; b:string }}
declare consume(p:Pair) {{}}
declare main() {{
    var p = Pair {{ a: "a"; b: "b" }}
    const a = p.a
    {body}
}}"#
        )
    };
    ownership_pair(
        "b\n",
        "use of moved",
        &pair("io.println(p.b)"),
        &pair("io.println(p.a)"),
    );
    ownership_pair(
        "",
        "use of moved",
        &pair("p.a = a; consume(p)"),
        &pair("consume(p)"),
    );
}

#[test]
fn reference_lifetimes_and_dangling_locals() {
    let ret = |expression: &str| {
        format!(
            r#"declare select<@a>(x:ref @a string):ref @a string {{
    const local = "temporary"
    return {expression}
}}
declare main() {{}}"#
        )
    };
    ownership_pair("", "conflicting access", &ret("x"), &ret("ref local"));
    let lifespan = |owner: &str| {
        format!(
            r#"declare select<@a, @b>(x:ref @a string,y:ref @b string):ref @a string {{
    return {owner}
}}
declare main() {{}}"#
        )
    };
    ownership_pair(
        "",
        "violates input lifetime",
        &lifespan("x"),
        &lifespan("y"),
    );
    let stored = |step: &str| {
        format!(
            r#"@bake(std.io)
declare main() {{
    var s = "hello"
    const alias = ref s
    {step}
    io.println(alias)
}}"#
        )
    };
    ownership_pair(
        "hello\n",
        "conflicting access",
        &stored("const copy = s.clone()"),
        &stored("const stolen = s"),
    );
}

#[test]
fn definite_initialization() {
    ownership_pair(
        "",
        "use of uninitialized",
        "declare main() { var x:int; x = 1; const y = x }",
        "declare main() { var x:int; const y = x }",
    );
}

#[test]
fn record_returns_and_disjoint_borrows() {
    runs(
        include_str!("fixtures/records.b"),
        "first\nnew\nsecond\n7\nother\n",
    );
    let program = |body: &str| {
        format!(
            r#"@bake(std.io)
declare type Pair {{ a:string; b:string }}
declare inspect(p:ref Pair) {{}}
declare main() {{ var p = Pair {{ a:"A"; b:"B" }}; {body} }}"#
        )
    };
    runs(
        &program("const r = ref p.a; const b = p.b; io.println(r); io.println(b)"),
        "A\nB\n",
    );
    rejects(
        &program("const r = ref p.a; const all = p; io.println(r)"),
        "conflicting access",
    );
    rejects(
        &program("const first = p.a; inspect(ref p)"),
        "use of moved",
    );
    rejects(
        &program("if true { const first = p.a }; inspect(ref p)"),
        "use of moved",
    );
    rejects(
        &program("const whole = ref p; p.b = \"new\"; io.println(whole.b)"),
        "conflicting access",
    );
}

#[test]
fn flow_example_and_conditional_replacement() {
    runs(
        include_str!("../../../examples/ownership_flow.b"),
        "left\nleft\nleft\nright\nright\nright\n",
    );
    runs(
        r#"@bake(std.io)
declare f(flag:boolean) {
    var x = "old"
    if flag { const moved = x }
    x = "new"
    const y:string
    if flag { y = x } else { y = "other" }
    io.println(y)
}
declare main() { f(true); f(false) }"#,
        "new\nother\n",
    );
    rejects(
        "declare main() { const s:string; if true { s = \"a\" }; s = \"b\" }",
        "immutable binding",
    );
    rejects(
        "declare main() { var n:int; while false { n = 1 }; const copy = n }",
        "uninitialized",
    );
    rejects(
        "declare main() { var x:string; x = x.clone() }",
        "uninitialized",
    );
}

#[test]
fn last_use_and_nested_loans() {
    let program = |body: &str| {
        format!(
            r#"@bake(std.io)
declare id(x:ref mut string):ref mut string {{ return x }}
declare main() {{ var s = "start"; const r = id(ref mut s); {body} }}"#
        )
    };
    runs(
        &program("r = \"end\"; const t = ref r; io.println(t); io.println(move s)"),
        "end\nend\n",
    );
    rejects(
        &program("const t = ref r; const stolen = s; io.println(t)"),
        "conflicting access",
    );
    rejects(
        &program("const t = ref r; r = \"bad\"; io.println(t)"),
        "conflicting access",
    );
    rejects(
        &program("for i in 0..2 { io.println(r); s = \"bad\" }"),
        "conflicting access",
    );
    rejects(
        &program("const stolen = s; if true { io.println(r) }"),
        "conflicting access",
    );
    runs(
        &program("if false { io.println(r) } else { io.println(move s) }"),
        "start\n",
    );
}

#[test]
fn returned_origin_constraints() {
    let program = |body: &str| {
        format!(
            r#"@bake(std.io)
declare first<@a,@b>(x:ref @a string,y:ref @b string):ref @a string {{ return x }}
declare forward(x:ref string):ref string {{
    const local = "local"
    return first(ref x,ref local)
}}
declare main() {{ var s = "one"; var t = "two"; {body} }}"#
        )
    };
    runs(
        &program(
            "const a = first(ref s,ref t); t = \"changed\"; io.println(a); io.println(forward(ref s))",
        ),
        "one\none\n",
    );
    rejects(
        &program("const a = forward(ref s); s = \"changed\"; io.println(a)"),
        "conflicting access",
    );
    rejects(
        "declare bad(x:ref string,y:ref string):ref string { return x }\ndeclare main() {}",
        "unambiguous input lifetime",
    );
    rejects(
        "declare bad(x:ref @a string):ref @a string { return x }\ndeclare main() {}",
        "undeclared lifetime",
    );
    rejects(
        "declare bad(x:ref string):ref string { const y = \"local\"; const a = ref y; return a }\ndeclare main() {}",
        "conflicting access",
    );
}

#[test]
fn loop_cleanup_and_reentry() {
    runs(
        r#"@bake(std.io)
declare main() {
    var x:string
    loop { x = "done"; break }
    io.println(x)
    var i = 0
    while i < 3 {
        const t = x.clone()
        i += 1
        if i == 2 { continue }
        io.println(i)
    }
    for j in 9223372036854775807..=9223372036854775807 { io.println(j) }
}"#,
        "done\n1\n3\n9223372036854775807\n",
    );
    rejects(
        "declare main() { var s = \"hello\"; loop { const x = s; continue } }",
        "use of moved",
    );
    rejects(
        "declare main() { var s = \"hello\"; loop { const x = s; break }; const t = s }",
        "use of moved",
    );
}

#[test]
fn literal_evaluation_precedes_layout() {
    let program = |fields: &str| {
        format!(
            r#"@bake(std.io)
declare type Pair {{ a:string; b:string }}
declare main() {{
    const s = "abc"
    const p = Pair {{ {fields} }}
    io.println(p.a)
    io.println(p.b)
}}"#
        )
    };
    runs(&program("b:s.clone(); a:s"), "abc\nabc\n");
    rejects(&program("b:s; a:s.clone()"), "use of moved");
    rejects(&program("a:s; a:s.clone()"), "duplicate field initializer");
}

#[test]
fn returned_record_borrows() {
    let program = |body: &str| {
        format!(
            r#"@bake(std.io)
declare type Pair {{ a:string; b:string }}
declare pass(p:ref mut Pair):ref mut Pair {{ return p }}
declare main() {{
    var p = Pair {{ a:"first"; b:"second" }}
    const view = pass(ref mut p)
    {body}
}}"#
        )
    };
    runs(
        &program("view.a = \"changed\"; io.println(view.b); io.println(p.a); pass(ref mut p)"),
        "second\nchanged\n",
    );
    rejects(
        &program("const stolen = p; io.println(view.a)"),
        "conflicting access",
    );
    rejects(
        &program("const stolen = view.b"),
        "cannot move out of borrowed",
    );
}
