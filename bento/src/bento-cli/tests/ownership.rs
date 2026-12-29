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

#[test]
fn mixed_records_preserve_independent_origins() {
    runs(
        include_str!("../../../examples/ownership_records.b"),
        "other\nkey\nowned\n",
    );
    let src = |body: &str| {
        format!(
            r#"@bake(std.io)
declare type Entry<@a> {{ key:ref @a string; value:string }}
declare make<@a>(x:ref @a string):Entry<@a> {{
    const local = "bad"
    return Entry {{ key:ref {body}; value:"owned" }}
}}
declare main() {{ var s = "ok"; const p = make(ref s); io.println(p.key) }}"#
        )
    };
    runs(&src("x"), "ok\n");
    rejects(&src("local"), "conflicting access");
    rejects(
        &src("x").replace("io.println(p.key)", r#"s = "changed"; io.println(p.key)"#),
        "conflicting access",
    );
    rejects(
        "declare type Box { x:ref int }\ndeclare put(p:ref mut Box) { const x = 1; p = Box { x:ref x } }\ndeclare main() {}",
        "borrowed storage",
    );
}

#[test]
fn exclusive_fields_transfer_and_shared_fields_clone() {
    let program = |body: &str| {
        format!(
            r#"@bake(std.io)
declare type Handle {{ target:ref mut int; name:ref string }}
declare main() {{
    var x = 1
    const name = "name"
    const h = Handle {{ target:ref mut x; name:ref name }}
    {body}
}}"#
        )
    };
    runs(
        &program("const k = h; k.target += 3; io.println(k.name); io.println(x)"),
        "name\n4\n",
    );
    rejects(&program("const k = h; h.target += 1"), "use of moved");
    rejects(&program("const k = h.clone()"), "cannot clone exclusive");
    rejects(
        &program("x += 1; io.println(h.target)"),
        "conflicting access",
    );
    runs(
        r#"@bake(std.io)
declare type Item { borrowed:ref string; owned:string }
declare inspect(x:ref Item) { io.println(x.borrowed); io.println(x.owned) }
declare main() { const s = "a"; const x = Item { borrowed:ref s; owned:"b" }; const y = x.clone(); inspect(ref y); io.println(x.owned) }"#,
        "a\nb\nb\n",
    );
}

#[test]
fn outlives_bounds_are_directional_and_transitive() {
    let program = |bounds: &str| {
        format!(
            r#"@bake(std.io)
declare shorten<{bounds}>(x:ref @a int,y:ref @c int):ref @c int {{ return x }}
declare main() {{ var x = 1; var y = 2; const z = shorten(ref x,ref y); io.println(z) }}"#
        )
    };
    runs(&program("@a:@b,@b:@c,@c"), "1\n");
    runs(&program("@a:@c,@c"), "1\n");
    rejects(&program("@c:@a,@a"), "violates input lifetime");
    rejects(&program("@a,@c"), "violates input lifetime");
    rejects(&program("@a:@missing,@c"), "undeclared lifetime");
    rejects(
        &program("@a:@c,@c").replace("io.println(z)", "x += 1; io.println(z)"),
        "conflicting access",
    );
    rejects(
        &program("@a:@c,@c").replace("io.println(z)", "y += 1; io.println(z)"),
        "conflicting access",
    );
}

#[test]
fn runtime_rebinding_and_reaching_definitions() {
    runs(
        include_str!("../../../examples/ownership_rebind.b"),
        "2\n2\n1\n3\n12\n12\n",
    );
    let program = |body: &str| {
        format!(
            "@bake(std.io)\ndeclare main() {{ var x = 1; var y = 2; var r = ref mut x; {body} }}"
        )
    };
    runs(
        &program(
            "const child = ref mut r; r = ref mut y; child += 3; r += 4; io.println(x); io.println(y)",
        ),
        "4\n6\n",
    );
    rejects(
        &program("const child = ref mut r; r += 3; io.println(child)"),
        "conflicting access",
    );
    rejects(
        &program("const child = ref r; r = ref mut y; x += 3; io.println(child)"),
        "conflicting access",
    );
    rejects(
        &program("r = ref mut y").replace("var r", "const r"),
        "immutable binding",
    );
    rejects(
        &program("{ var local = 3; r = ref mut local }; io.println(r)"),
        "conflicting access",
    );
    for target in ["x", "y"] {
        rejects(
            &program(&format!(
                "if true {{ r = ref mut y }}; {target} += 1; io.println(r)"
            )),
            "conflicting access",
        );
        rejects(
            &program(&format!(
                "for i in 0..2 {{ r = ref mut y }}; {target} += 1; io.println(r)"
            )),
            "conflicting access",
        );
    }
    runs(
        &program("var p = ref x; p = ref y; x += 2; io.println(p)"),
        "2\n",
    );
}

#[test]
fn destructors_require_intact_instances() {
    let program = |body: &str| {
        format!(
            r#"@bake(std.io)
declare class C {{ pub label:string; pub n:int; declare drop(self:ref mut Self) {{ io.println(self.label); io.println(self.n) }} }}
declare main() {{ var c:C; {body} }}"#
        )
    };
    let init = r#"c = C { label:"ok"; n:1 }"#;
    runs(
        &program(&format!("{init}; c.n += 1; if true {{ const other = c }}")),
        "ok\n2\n",
    );
    rejects(
        &program(&format!("{init}; const s = c.label")),
        "partial move",
    );
    rejects(
        &program(&format!("{init}; const s = move c.n")),
        "partial move",
    );
    rejects(&program("c.n = 1"), "initialized before field");
    rejects(
        &program(&format!("{init}; const other = c; c.n = 1")),
        "initialized before field",
    );
    runs(
        &program("for i in 0..2 { var local:C; if i == 0 { local = C { label:\"once\"; n:1 } } }"),
        "once\n1\n",
    );
}

#[test]
fn overwrite_through_exclusive_class_reference() {
    runs(
        r#"@bake(std.io)
declare class C { pub s:string; declare drop(self:ref mut Self) { io.println(self.s) } }
declare replace(x:ref mut C) { x = C { s:"two" } }
declare main() {
    var c = C { s:"one" }
    replace(ref mut c)
    const r = ref mut c
    r = C { s:"three" }
}"#,
        "one\ntwo\nthree\n",
    );
}

#[test]
fn rebinding_respects_record_boundaries() {
    let src = |body: &str| {
        format!(
            r#"@bake(std.io)
declare type View {{ name:ref string; n:int }}
declare type Outer {{ inner:ref mut View }}
declare main() {{
    const s = "stable"
    var a = View {{ name:ref s; n:1 }}
    var b = View {{ name:ref s; n:2 }}
    {body}
}}"#
        )
    };
    runs(
        &src("var r = ref mut a; r = ref mut b; r.n += 1; io.println(b.n)"),
        "3\n",
    );
    rejects(
        &src("var o = Outer { inner:ref mut a }; const local = \"bad\"; o.inner.name = ref local"),
        "borrowed storage",
    );
    rejects(
        &src("var r = ref mut a; r.n = ref mut b.n"),
        "borrowed storage",
    );
}

#[test]
fn constructors_methods_and_defaults() {
    runs(include_str!("../../../examples/counter.b"), "11\n");
    runs(
        r#"@bake(std.io)
declare class Gauge {
    label:string = "gauge"
    value:f32 = 1.5
    pub count:u128 = 18446744073709551616
    declare pub new():Self { const g:Self=Self {}; return g }
    declare double(self:ref mut Self){self.value*=2}
    declare pub tick(self:ref mut Self){self.double(); self.count+=1}
    declare pub read(self:ref Self):ref f32 {return self.value}
    declare drop(self:ref mut Self){io.println(self.label)}
}
declare type Device {
    gauge:Gauge
    declare pub tick(self:ref mut Self){self.gauge.tick()}
}
declare main(){
    var d=Device {gauge:Gauge.new()}
    d.tick()
    io.println(d.gauge.read())
    io.println(d.gauge.count)
    d.gauge=Gauge.new()
    io.println(d.gauge.read())
}"#,
        "3\n18446744073709551617\ngauge\n1.5\ngauge\n",
    );
}

#[test]
fn method_visibility_and_borrows() {
    let class = r#"@bake(std.io)
declare class C {
    x:int=1
    declare private(self:ref Self) {}
    declare pub read(self:ref Self):ref int {return self.x}
    declare pub update(self:ref mut Self){self.x+=1}
    declare pub take(self:ref mut Self,other:ref Self){}
    declare drop(self:ref mut Self){}
}"#;
    for (body, message) in [
        ("io.println(c.x)", "private field"),
        ("c.x=3", "private field"),
        ("const a=C { x:2 }", "private field"),
        ("c.private()", "private method"),
        ("c.drop()", "destructor"),
        ("const a=C {}; a.update()", "immutable binding"),
        ("const r=c.read(); c.update(); io.println(r)", "borrow"),
        ("c.take(ref c)", "borrow"),
        ("const a=c; c.read()", "moved"),
    ] {
        rejects(
            &format!("{class}\ndeclare main(){{var c=C {{}}; {body}}}"),
            message,
        );
    }
    for (member, message) in [
        ("x:u8=256", "out-of-range"),
        ("x:int=false", "field default"),
        ("x:int; declare pub new():int {return 1}", "constructor"),
        (
            "x:int; declare drop(self:ref Self){}",
            "expected declare drop",
        ),
        ("x:int; declare pub f(self:int){}", "first parameter"),
    ] {
        rejects(
            &format!("declare class C {{ {member} }}\ndeclare main(){{}}"),
            message,
        );
    }
}

#[test]
fn comparisons_observe_string_owners_and_drop_temporaries() {
    runs(
        r#"@bake(std.io)
declare class Marker {
    declare pub new():Self{return Self {}}
    declare drop(self:ref mut Self){io.println("done")}
}
declare main(){
    const m=Marker.new()
    const x="world"
    io.println(x=="world" && "hello"!=x)
    io.println(x)
    io.println(move x=="world")
    io.println('\n' as int)
}"#,
        "true\nworld\ntrue\n10\ndone\n",
    );
    rejects(
        r#"declare main(){const x="a"; const y=x==move x}"#,
        "borrowed",
    );
}

#[test]
fn enum_dispatch_and_joins() {
    runs(
        include_str!("../../../examples/enums.b"),
        "north\n12\n3.14159265358979\n",
    );
    runs(
        r#"@bake(std.io)
declare enum E { None; Value(n:int) }
declare make(n:ref mut int):E {n+=1; return E.Value(n)}
declare unwrap(e:E):int {
    proof { result > 0 } incorrect {return -1}
    match e {
        case E.None {return 0}
        case Value(n) {return n}
    }
}
declare main(){
    var count=0
    const n:int
    match make(ref mut count) {
        case None {n=0}
        case Value(v) {n=v}
    }
    io.println(n)
    io.println(count)
    io.println(unwrap(E.None))
    io.println(unwrap(Value(3)))
}"#,
        "1\n1\n-1\n3\n",
    );
}

#[test]
fn enum_payload_owners_and_loans() {
    runs(
        r#"@bake(std.io)
declare type Pair {label:string; count:u8}
declare enum Event { Empty; Text(s:string); Data(pair:Pair) }
declare show(e:ref Event){
    match e {case Text(s){io.println(s)}; case _ {}}
}
declare main(){
    var x=Event.Text("hello")
    show(ref x)
    const y=x.clone()
    match y {case Text(s){io.println(s)}; case _ {}}
    x=Event.Data(Pair{label:"count"; count:3})
    match ref mut x {case Data(p){p.count+=2}; case _ {}}
    match x {case Data(p){io.println(p.label); io.println(p.count)}; case _ {}}
}"#,
        "hello\nhello\ncount\n5\n",
    );
    let source = |body: &str| {
        format!(
            "declare enum E {{Text(s:string); Empty}}\ndeclare main(){{var e=Text(\"hi\"); {body}}}"
        )
    };
    rejects(&source("match e {case _ {}}; const y=e"), "moved");
    rejects(
        &source("match ref e {case Text(s){e=Empty; const t=s.clone()}; case _ {}}"),
        "borrowed",
    );
    rejects(
        &source("match ref e {case Text(s){const t=s}; case _ {}}"),
        "cannot move out",
    );
}

#[test]
fn enum_diagnostics() {
    for (body, message) in [
        ("match e {case A {}}", "non-exhaustive"),
        ("match e {case A {}; case A {}}", "duplicate case"),
        ("match e {case _ {}; case A {}}", "unreachable case"),
        ("match e {case C {}}", "unknown variant"),
        ("match e {case B(x) {}; case A {}}", "expects 2 bindings"),
        ("match e {case B(x,x) {}; case A {}}", "duplicate binding"),
        (
            "match e {case B(x,_) {}; case A {}}; const y=x",
            "unknown binding",
        ),
        ("const x=E.B(true,1)", "expected owned int"),
        ("const x=B(1)", "expects 2 arguments"),
        ("const x=E.Unknown", "unknown enum variant"),
        ("match 1 {case _ {}}", "expects an enum"),
    ] {
        rejects(
            &format!("declare enum E {{A; B(x:int,y:int)}}\ndeclare main(){{const e=A; {body}}}"),
            message,
        );
    }
    rejects(
        "declare enum E { A; A }\ndeclare main(){}",
        "duplicate enum variant",
    );
    rejects(
        "declare enum E { A(x:ref int) }\ndeclare main(){}",
        "must be owned",
    );
    rejects(
        "declare enum E { A(x:E) }\ndeclare main(){}",
        "recursive value",
    );
    rejects(
        "declare enum E { A }\ndeclare enum F { A }\ndeclare main(){const a=A}",
        "ambiguous variant",
    );
}

#[test]
fn generic_values_and_trait_dispatch() {
    runs(
        include_str!("../../../examples/generics.b"),
        "Ada\n42\nBento\n",
    );
    runs(
        r#"@bake(std.io)
declare trait Step { declare step(self:ref mut Self, amount:int):int }
declare type Counter:Step {
    value:int
    declare pub step(self:ref mut Self, amount:int):int {
        self.value += amount
        return self.value
    }
}
declare apply<T:Step>(obj:ref mut T):int { return obj.step(3) }
declare repeat<T>(x:T, count:int):T {
    if count == 0 { return x }
    return repeat<T>(x, count - 1)
}
declare main() {
    var c = Counter { value: 4 }
    io.println(apply(ref mut c))
    io.println(c.value)
    io.println(repeat("again", 4))
    io.println(repeat<u8>(16, 1) >> 2)
}"#,
        "7\n7\nagain\n4\n",
    );
}

#[test]
fn generic_classes_and_borrowed_results() {
    runs(
        r#"@bake(std.io)
declare class Cell<T> {
    value:T
    declare pub new(value:T):Self { return Self { value: value } }
    declare pub read(self:ref Self):ref T { return self.value }
    declare drop(self:ref mut Self) { io.println("drop") }
}
declare get<@a,T>(c:ref @a Cell<T>):ref @a T { return c.read() }
declare main() {
    const c = Cell<string>.new("hello")
    const x = get(ref c)
    io.println(x)
    const d = Cell.new(12)
    io.println(get(ref d))
}"#,
        "hello\n12\ndrop\ndrop\n",
    );
}

#[test]
fn generic_enum_specializations() {
    runs(
        r#"@bake(std.io)
declare enum Maybe<T> { Some(value:T); Empty }
declare unwrap<T>(m:Maybe<T>,fallback:T):T {
    match m {
        case Maybe.Some(value) { return value }
        case Maybe.Empty { return fallback }
    }
}
declare main() {
    const a:Maybe<string> = Empty
    io.println(unwrap(a, "fallback"))
    io.println(unwrap(Some(3), 5))
    const b = Maybe<string>.Some("value")
    io.println(unwrap(b, "unused"))
}"#,
        "fallback\n3\nvalue\n",
    );
}

#[test]
fn reject_invalid_trait_implementations_and_bounds() {
    let tr = "declare trait Read { declare read(self:ref Self):int }";
    for (item, message) in [
        ("declare class Bad:Read {}", "missing method"),
        (
            "declare class Bad:Read { declare read(self:ref Self):int { return 0 } }",
            "public method",
        ),
        (
            "declare class Bad:Read { declare pub read(self:ref mut Self):int { return 0 } }",
            "matching trait",
        ),
        (
            "declare class Bad:Read { declare pub read(self:ref Self):string { return \"bad\" } }",
            "matching trait",
        ),
        ("declare f<T:Unknown>(x:T) {}", "unknown trait"),
        (
            "declare f<T,T>(x:T) {}",
            "duplicate or reserved type parameter",
        ),
        ("declare class Bad:Unknown {}", "unknown trait"),
    ] {
        rejects(&format!("{tr}\n{item}\ndeclare main() {{}}"), message);
    }
    rejects(
        &format!("{tr}\ndeclare f<T:Read>(x:T) {{}}\ndeclare main() {{ f(1) }}"),
        "does not implement trait",
    );
    rejects(
        &format!(
            "{tr}\ndeclare type Holder<T:Read> {{ item:T }}\ndeclare main() {{ const h = Holder {{item:1}} }}"
        ),
        "does not implement trait",
    );
}

#[test]
fn generic_calls_preserve_ownership_and_type_checks() {
    rejects(
        "declare take<T>(x:T) {}\ndeclare main() { const s = \"moved\"; take(s); take(s) }",
        "use of moved binding",
    );
    rejects(
        "declare both<T>(a:ref T,b:ref mut T) {}\ndeclare main() { var x = 3; both(ref x, ref mut x) }",
        "borrow",
    );
    rejects(
        "declare same<T>(a:T,b:T) {}\ndeclare main() { same(1,true) }",
        "conflicting types",
    );
    rejects("declare f<T>() {}\ndeclare main() { f() }", "cannot infer");
    rejects(
        "declare f<T>(x:T) {}\ndeclare main() { f<int,string>(1) }",
        "expected 1 type arguments",
    );
    rejects(
        "declare f<T>(x:T) {}\ndeclare main() { f<Missing>(1) }",
        "unknown type",
    );
}

#[test]
fn lifetime_and_type_arguments_share_the_same_list() {
    runs(
        r#"@bake(std.io)
declare type View<@a,T> { item:ref @a T }
declare view<@a,T>(item:ref @a T):View<@a,T> { return View { item:ref item } }
declare main() {
    const number = 42
    const v:View<int>=view(ref number)
    io.println(v.item >= 42)
}"#,
        "true\n",
    );
    rejects(
        "declare unused<T>(x:Unknown):T { return x }\ndeclare main() {}",
        "unknown type",
    );
}

#[test]
fn prelude_enums_propagate_both_paths() {
    runs(
        include_str!("../../../examples/errors.b"),
        "42\nempty\nBento\n1\nmissing name\n",
    );
    runs(
        r#"@bake(std.io)
declare flatten<T>(x:Option<Option<T>>):Option<T> {return Some(x??)}
declare print(x:Option<string>) {
    match x {case Some(s){io.println(s)};case none {io.println("nothing")}}
}
declare main() {
    print(flatten<string>(Some(Some("nested"))))
    print(flatten<string>(Some(none)))
    print(Option<string>.None)
    print(none)
}"#,
        "nested\nnothing\nnothing\nnothing\n",
    );
}

#[test]
fn result_early_return_preserves_order_and_cleanup() {
    runs(
        r#"@bake(std.io)
declare class Guard {
    declare drop(self:ref mut Self){io.println("drop")}
}
declare type Failure { reason:string }
declare read(ok:boolean):Result<int,Failure>{
    io.println("read")
    if ok {return Ok(7)}
    return Err(Failure {reason:"bad"})
}
declare before():string {io.println("before");return "value"}
declare combine(a:string,b:int):string {io.println(b);return a}
declare run(ok:boolean):Result<string,Failure>{
    const guard = Guard {}
    return Ok(combine(before(),read(ok)?))
}
declare main(){
    match run(false){case Ok(v){io.println(v)};case Err(e){io.println(e.reason)}}
    match run(true){case Ok(v){io.println(v)};case Err(e){io.println(e.reason)}}
}"#,
        "before\nread\ndrop\nbad\nbefore\nread\n7\ndrop\nvalue\n",
    );
}

#[test]
fn propagation_in_loops_and_short_circuit_expressions() {
    runs(
        r#"@bake(std.io)
declare check(n:int):Option<boolean> {
    io.println(n)
    if n == 2 {return none}
    return Some(true)
}
declare work():Option<int>{
    if false && check(9)? {return Some(9)}
    var n = 0
    while check(n)? {n+=1; continue}
    return Some(n)
}
declare main() {
    match work(){case Some(n){io.println(n)};case None{io.println("stop")}}
}"#,
        "0\n1\n2\nstop\n",
    );
}

#[test]
fn propagation_checks_types_and_ownership() {
    for (source, error) in [
        ("declare main(){const x=1?}", "? expects Option or Result"),
        (
            "declare main(){const x=Some(1)?}",
            "function returning Option",
        ),
        (
            "declare f(x:Option<int>):Result<int,string>{return Ok(x?)}",
            "function returning Option",
        ),
        (
            "declare f(x:Result<int,string>):Option<int>{return Some(x?)}",
            "function returning Result",
        ),
        (
            "declare f(x:Result<int,string>):Result<int,int>{return Ok(x?)}",
            "cannot propagate error string as int",
        ),
        (
            "declare f(x:ref Option<string>):Option<string>{return Some(x?)}",
            "requires an owned",
        ),
        (
            "declare f(x:Option<string>):Option<string>{const s=x?;return x}",
            "use of moved",
        ),
        (
            "declare f(x:Result<int,string>):int{match x {case Ok(n){return n}}}",
            "missing Err",
        ),
        (
            "declare f():Result<int,string>{return Err(1)}",
            "expected owned string",
        ),
    ] {
        let full = if source.contains("main()") {
            source.into()
        } else {
            format!("{source}\ndeclare main(){{}}")
        };
        rejects(&full, error);
    }
}

#[test]
fn propagation_context_and_reborrows() {
    runs(
        r#"@bake(std.io)
declare type Data { item:Option<int>; status:Result<int,string> }
declare validate():Result<int,string> { return Ok(3) }
declare read():Result<int,string> {
    const d = Data {item:none; status:Ok(5)}
    validate()?
    const text = Ok("ready")?
    io.println(text)
    const check:Result<int,string> = Ok(1)
    check?
    const n:int = Ok(4)?
    return Ok(d.status? + n)
}
declare main(){
    match read(){case Ok(n){io.println(n)};case Err(s){io.println(s)}}
}"#,
        "ready\n9\n",
    );
    rejects(
        r#"declare consume(a:ref int,b:int){}
declare change(a:ref mut int):Option<int>{a+=1;return Some(1)}
declare work():Option<int>{
    var n=0
    consume(ref n,change(ref mut n)?)
    return Some(n)
}
declare main(){}"#,
        "borrow",
    );
}

#[test]
fn fixed_arrays_tuples_and_nested_places() {
    runs(
        include_str!("../../../examples/aggregates.b"),
        "total\n62\n",
    );
    runs(
        r#"@bake(std.io)
declare identity<T>(value:T):T { return value }
declare bump(x:ref mut int) { x += 1 }
declare main() {
    var rows:[[u8; 2]; 2] = [[1,2],[3,4]]
    const i:usize = 1
    rows[i][i] += rows[0][i]
    rows[i][0] = rows[i][i]
    io.println(rows[1][0])
    var entries = identity([(1,"one"),(2,"two")])
    bump(ref mut entries[i].0)
    io.println(entries[i].0)
    const label = entries[i].1.clone()
    entries[i].1 = "updated"
    io.println(label)
    io.println(entries[1].1)
    const nested:((int,boolean),(char,)) = ((1,true),('界',))
    io.println(nested.0.1)
    io.println(nested.1.0)
}"#,
        "6\n3\ntwo\nupdated\ntrue\n界\n",
    );
}

#[test]
fn index_evaluation_and_control_flow() {
    runs(
        r#"@bake(std.io)
declare next(i:ref mut int):int { i += 1; return i - 1 }
declare main(){
    var a = [1,2,3]
    var i = 0
    a[next(ref mut i)] += a[next(ref mut i)]
    io.println(i)
    io.println(a[0])
    io.println(false && a[99+i] == 0)
    while i < 3 && a[i] == 3 { i += 1 }
    io.println(i)
}"#,
        "2\n3\nfalse\n3\n",
    );
    let result = invoke(
        "run",
        "declare main(){const a=[1,2]; const i=2; const v=a[i]}",
    );
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("array index out of bounds"));
}

#[test]
fn aggregate_ownership_and_diagnostics() {
    runs(
        r#"@bake(std.io)
declare main(){
    var a = ["left","right"]
    const left = move a[0]
    const r = ref a[1]
    a[0] = "again"
    io.println(r)
    const pair = (left,a)
    const moved = pair.1[1]
    io.println(pair.0)
    io.println(moved)
}"#,
        "right\nleft\nright\n",
    );
    for (body, message) in [
        ("const a=[1,true]", "expected Owned int"),
        ("const a:[int;3]=[1,2]", "expected array length 3"),
        ("const a:(int,int)=(1,)", "expected 2 tuple elements"),
        ("const a=[1,2]; const x=a[2]", "out of bounds"),
        ("const a=[1,2]; const x=a[-1]", "out of bounds"),
        ("const a=[1,2]; const x=a[true]", "index must be an integer"),
        ("const a=(1,2); const x=a.2", "invalid tuple index"),
        ("const a=(1,2); const x=a[1]", "indexing requires an array"),
        ("const a=[1,2]; const i=1; a[i]=4", "immutable binding"),
        (
            "var a=[1,2]; const i=1; const r=ref a[i]; a[0]=4; io.println(r)",
            "conflicting access",
        ),
        (
            r#"const a=["a","b"]; const s=a[1]; io.println(a[1])"#,
            "use of moved",
        ),
        (
            r#"const a=["a","b"]; const i=1; const s=a[i]"#,
            "cannot move out",
        ),
        (
            r#"var a=["a","b"]; if true {const s=a[1]}; const i=0; io.println(a[i])"#,
            "use of moved",
        ),
    ] {
        rejects(&format!("@bake(std.io)\ndeclare main(){{{body}}}"), message);
    }
}

#[test]
fn projections_on_results_and_borrowed_elements() {
    runs(
        r#"@bake(std.io)
declare get<T>(a:ref [T;2],i:int):ref T { return ref a[i] }
declare pair():(int,string) { return (4,"four") }
declare class Counter {
    pub n:int
    declare pub inc(self:ref mut Self) { self.n += 1 }
}
declare main(){
    const i=1
    io.println(pair().1)
    io.println([3,4][i])
    io.println((2,3).1)
    var counters=[Counter {n:0},Counter {n:1}]
    counters[i].inc()
    const selected=get(ref counters,i)
    io.println(selected.n)
}"#,
        "four\n4\n3\n2\n",
    );
}

#[test]
fn receiver_shorthand() {
    let program = |body: &str| {
        format!(
            r#"@bake(std.io)
struct Note {{ pub text:string }}
impl Note {{
    declare pub set(ref mut self, text:string) {{ self.text = text }}
    declare pub show(ref self) {{ io.println(self.text) }}
    declare pub take(self):string {{ return self.text }}
}}
declare main() {{
    var note = Note {{ text:"a" }}
    {body}
}}"#
        )
    };
    runs(
        &program(r#"note.show(); note.set("b"); io.println(note.take())"#),
        "a\nb\n",
    );
    rejects(&program("const text = note.take(); note.show()"), "moved");
    rejects("declare f(ref self) {}\ndeclare main() {}", "unexpected");
    rejects(
        "struct A {}\nimpl A { declare f(n:int, self) {} }\ndeclare main() {}",
        "unexpected",
    );
}
