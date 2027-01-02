use std::{fs, path::Path, process::Command};

fn analyze(exe: &Path, file: &Path, error: Option<&str>) {
    let source = fs::read_to_string(file).unwrap();
    let rust = Command::new(env!("CARGO_BIN_EXE_parcel"))
        .arg("check")
        .arg(file)
        .output()
        .unwrap();
    assert_eq!(
        rust.status.success(),
        error.is_none(),
        "Rust disagreed on {source}: {}",
        String::from_utf8_lossy(&rust.stderr)
    );
    let output = Command::new(exe)
        .env("PARCEL_SOURCE", file)
        .env_remove("PARCEL_AST_ONLY")
        .env_remove("PARCEL_MIR")
        .output()
        .unwrap();
    assert!(output.status.success(), "{file:?}: {output:?}");
    let tree = String::from_utf8(output.stdout).unwrap();
    if let Some(message) = error {
        let mut fields = tree.splitn(4, ' ');
        assert_eq!(fields.next(), Some("Error"), "accepted {source}");
        let start = fields.next().unwrap().parse::<usize>().unwrap();
        let end = fields.next().unwrap().parse::<usize>().unwrap();
        assert!(
            source.get(start..end).is_some() && fields.next().unwrap().contains(message),
            "{source}: {tree}"
        );
        return;
    }
    assert!(!tree.starts_with("Error"), "{file:?}: {tree}");
    let rows: Vec<_> = tree.lines().collect();
    for (i, row) in rows.iter().enumerate() {
        let cols: Vec<_> = row.split_whitespace().collect();
        assert_eq!(cols[0].parse::<usize>().unwrap(), i);
        let start = cols[2].parse::<usize>().unwrap();
        let end = cols[3].parse::<usize>().unwrap();
        assert!(source.get(start..end).is_some());
        let target = cols[4].parse::<isize>().unwrap();
        assert!(target == -1 || (target as usize) < rows.len());
        if matches!(
            cols[1],
            "Call" | "Var" | "Const" | "Function" | "Parameter" | "Number" | "Decimal"
        ) {
            assert!(cols.len() >= 6, "missing type for {row} in {file:?}");
        }
    }
    assert!(rows.last().unwrap().contains(" Module "));
}

fn verify_lowering(exe: &Path, root: &Path) {
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            verify_lowering(exe, &path);
            continue;
        }
        if path.extension().is_none_or(|ext| ext != "parcel") || path.ends_with("package.parcel") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        let output = Command::new(exe)
            .env("PARCEL_SOURCE", &path)
            .env("PARCEL_AST_ONLY", "1")
            .output()
            .unwrap();
        assert!(output.status.success(), "{path:?}: {output:?}");
        let tree = String::from_utf8(output.stdout).unwrap();
        let mut stack = vec![];
        for (i, line) in tree.lines().enumerate() {
            let row: Vec<_> = line.split_whitespace().collect();
            assert_eq!(row[0], i.to_string(), "{path:?}: {line}");
            assert_ne!(row[1], "Group");
            let start = row[2].parse::<usize>().unwrap();
            let end = row[3].parse::<usize>().unwrap();
            let arity = row[4].parse::<usize>().unwrap();
            assert!(source.get(start..end).is_some());
            let mut right = end;
            for _ in 0..arity {
                let (a, b) = stack.pop().unwrap();
                assert!(start <= a && b <= right, "{path:?}: {line}");
                right = a;
            }
            stack.push((start, end));
        }
        assert_eq!(stack.len(), 1);
        assert!(tree.lines().last().unwrap().contains(" Module "));
    }
}

#[test]
fn compare_bootstrap_semantics() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir
        .path()
        .join("semantic")
        .with_extension(std::env::consts::EXE_EXTENSION);
    assert!(
        Command::new(env!("CARGO_BIN_EXE_parcel"))
            .args(["build", "compiler/drivers/check.parcel", "-o"])
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    // Start the largest import graphs first. Only read-only fixtures can
    // run alongside the cases that repeatedly rewrite case.parcel.
    let sources = [
        "compiler/drivers/check.parcel",
        "compiler/tests/mir_tests.parcel",
        "compiler/tests/semantic_tests.parcel",
        "compiler/drivers/main.parcel",
        "compiler/drivers/parse.parcel",
        "compiler/tests/lexer_tests.parcel",
        "compiler/tests/parser_tests.parcel",
        "examples/stdlib.parcel",
        "examples/files_tests.parcel",
        "examples/system_tests.parcel",
        "examples/net_tests.parcel",
    ];
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4);
    let pending = std::sync::Mutex::new(sources.into_iter());
    let check_sources = || loop {
        let source = pending.lock().unwrap().next();
        let Some(source) = source else { break };
        compare_mir(&exe, Path::new(source), None);
    };
    std::thread::scope(|scope| {
        for _ in 1..workers {
            scope.spawn(check_sources);
        }
        check_cases(&exe, dir.path());
        check_sources();
    });
}

fn check_cases(exe: &Path, dir: &Path) {
    for root in ["examples", "std", "compiler"] {
        verify_lowering(exe, Path::new(root));
    }
    for name in [
        "closure_tests",
        "function_tests",
        "mvp",
        "ownership",
        "ownership_flow",
        "ownership_rebind",
        "ownership_records",
        "contracts",
        "counter",
        "aggregates",
        "enums",
        "errors",
        "tests",
    ] {
        analyze(exe, Path::new(&format!("examples/{name}.parcel")), None);
    }
    let path = dir.join("case.parcel");
    module_cases(exe, dir);
    ownership_cases(exe, &path);
    closure_cases(exe, &path);
    ffi_cases(exe, &path);
    standard_cases(exe, &path);
    specialization_cases(exe, &path);
    fs::write(
        &path,
        "declare main() { const n = twice(3) }\ndeclare twice(x:int):int { return x * 2 }",
    )
    .unwrap();
    analyze(exe, &path, None);
    for body in [
        "var x:int; if true { x = 1 } else { x = 2 }; const y = x",
        "const x = 1 + 2 * 3; const y = x > 3 && true",
        "var x = 2; while x > 0 { x -= 1 }",
        "const lo:i8 = -128; const hi:u8 = 255",
        "const n:i128 = -170141183460469231731687303715884105728",
        "const pair = (42, true); const b:boolean = pair.1",
    ] {
        fs::write(&path, format!("declare main() {{ {body} }}")).unwrap();
        analyze(exe, &path, None);
    }
    for (source, message) in [
        ("declare main(x:int){}", "expected declare main"),
        ("declare main(){ const a = missing }", "unknown binding"),
        ("declare main(){ const x:u8 = 256 }", "out of range"),
        ("declare main(){ const x:i8 = -129 }", "out of range"),
        (
            "declare main(){ const x:int = 9223372036854775808 }",
            "out of range",
        ),
        ("declare main(){ no_such_call() }", "unknown function"),
        (
            "declare main(){ const x = 1; const x = 2 }",
            "duplicate binding",
        ),
        (
            "declare main(){ if true { const x = 1 }; const y = x }",
            "unknown binding",
        ),
        (
            "declare main(){ var x:int; if true { x = 3 }; const y = x }",
            "uninitialized",
        ),
        (
            "declare main(){ var x:int; while false { x = 3 }; const y = x }",
            "uninitialized",
        ),
        ("declare main(){ const x = 1; x = 2 }", "immutable"),
        ("declare main(){ const n:int = true }", "expected int"),
        ("declare main(){ var n = 1; n = false }", "expected int"),
        (
            "declare main(){ const n = true + false }",
            "invalid operands",
        ),
        ("declare main(){ if 42 {} }", "expected boolean"),
        ("declare main(){ break }", "outside loop"),
        ("declare main(){ const n:Unknown = 1 }", "unknown type"),
        (
            "declare main(){ f(1) }\ndeclare f(x:string){}",
            "expected string",
        ),
        ("declare main(){ f() }\ndeclare f(x:int){}", "too few"),
        ("declare main(){ f(1) }\ndeclare f(){}", "too many"),
        (
            "declare main(){ const n = 1; f(ref mut n) }\ndeclare f(x:ref mut int){}",
            "immutable",
        ),
        (
            "declare main(){}\ndeclare f():int { return false }",
            "expected int",
        ),
        (
            "declare main(){}\ndeclare f(x:boolean):int { if x { return 1 } }",
            "missing return",
        ),
        (
            "declare main(){}\ndeclare main(){}",
            "duplicate declaration",
        ),
        (
            "declare type T { x:int }\ndeclare main(){ const t = T { x:true } }",
            "expected int",
        ),
        (
            "declare type T { x:int }\ndeclare main(){ const t = T { x:1 }; const v = t.y }",
            "unknown member",
        ),
        ("declare main(){ const xs = [1,true] }", "expected int"),
        (
            "declare main(){ const x = (1,2); const y = x.2 }",
            "tuple field",
        ),
        (
            "declare enum E { A; B }\ndeclare main(){ match E.A { case A {} } }",
            "non-exhaustive",
        ),
    ] {
        fs::write(&path, source).unwrap();
        analyze(exe, &path, Some(message));
    }
}

fn compare_mir(exe: &Path, file: &Path, expected: Option<&str>) {
    let source = fs::read_to_string(file).unwrap();
    let rust = Command::new(env!("CARGO_BIN_EXE_parcel"))
        .arg("check")
        .arg(file)
        .output()
        .unwrap();
    assert_eq!(
        rust.status.success(),
        expected.is_none(),
        "{source}: {}",
        String::from_utf8_lossy(&rust.stderr)
    );
    let output = Command::new(exe)
        .env("PARCEL_SOURCE", file)
        .env_remove("PARCEL_AST_ONLY")
        .env("PARCEL_MIR", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let dump = String::from_utf8(output.stdout).unwrap();
    if let Some(message) = expected {
        assert!(
            dump.starts_with("Error ") && dump.contains(message),
            "{source}: {dump}"
        );
        return;
    }
    assert!(dump.contains(" Entry "), "{source}: {dump}");
    let size = dump.lines().count() as isize;
    for (pc, row) in dump.lines().enumerate() {
        let cols: Vec<_> = row.split_whitespace().collect();
        assert_eq!(cols.len(), 7);
        assert_eq!(cols[0].parse::<usize>().unwrap(), pc);
        for edge in &cols[5..] {
            assert!((-1..size).contains(&edge.parse::<isize>().unwrap()));
        }
    }
}

fn closure_cases(exe: &Path, file: &Path) {
    for (source, message) in [
        (
            "declare class Item { pub x:int; declare drop(ref mut self) {} }\ndeclare main() { const t = Item { x:3 }; const f:fn():int = ():int => t.x; f() }",
            "destructor",
        ),
        (
            "declare type R<@a> { x:ref @a int }\ndeclare main() { const n = 1; const t = R { x:ref n }; const f:fn():int = ():int => t.x; f() }",
            "borrowed callable",
        ),
    ] {
        fs::write(file, source).unwrap();
        compare_mir(exe, file, Some(message));
    }
    for (body, error) in [
        ("const f = (n:int):int => n + x; f(3); f(4)", None),
        (
            "var f = [ref mut x] ():int => { x += 1; return x }; f(); x = 5",
            None,
        ),
        ("const f = (n:ref int):int => n; f(ref x)", None),
        (
            "const f = [ref x] ():ref int => ref x; const a = f(); const y = a; x = 3",
            None,
        ),
        (
            "const f = [ref x] ():ref int => ref x; const a = f(); x = 3; const y = a",
            Some("conflicting"),
        ),
        (
            "var f = [ref mut x] ():int => x; var g = f; f(); g()",
            Some("moved"),
        ),
        (
            "var f = [ref mut x] ():int => x; x = 3; f()",
            Some("conflicting"),
        ),
        (
            "var f = [ref mut x] ():int => x; var g = [ref mut x] ():int => x; f(); g()",
            Some("conflicting"),
        ),
        ("const f = [ref mut x] ():int => x", Some("var closure")),
        ("const f = [ref x] (x:int):int => x", Some("captured local")),
        (
            "const f = [ref x, ref x] ():int => x",
            Some("duplicate closure capture"),
        ),
        (
            "var outer = [ref mut x] ():int => { var inner = [ref mut x] ():int => x; x = 2; return inner() }; outer()",
            Some("conflicting"),
        ),
        ("const f:fn():int = [ref x] ():int => x; f(); x = 3", None),
        (
            "var f:fn mut():int = [ref mut x] ():int => x; f(); x = 3",
            None,
        ),
        (
            "const f:fn():int = [ref x] ():int => x; x = 3; f()",
            Some("conflicting"),
        ),
        (
            "var f:fn mut():int = [ref mut x] ():int => x; var g = f; f(); g()",
            Some("moved"),
        ),
        (
            "const f:fn():int = [ref x] ():int => x; const g:fn():int = f",
            Some("borrowed closure"),
        ),
        (
            "var f = ():int => x; const g:fn():int = f",
            Some("signature mismatch"),
        ),
        ("const f:fn():boolean = value", Some("signature mismatch")),
        ("const f:fn mut():int = value; f()", Some("mutable binding")),
        (
            "var f:fn mut():int = value; var g = ref mut f; f(); g()",
            Some("conflicting"),
        ),
        ("const f = value; f(1)", Some("argument count")),
        (
            r#"const s = "a"; const f = ():string => s.clone(); const t = s; f()"#,
            Some("moved"),
        ),
        (
            r#"const s = "a"; const f = ():string => s; f()"#,
            Some("move through"),
        ),
        (
            r#"const s = "a"; const f:fn():string = ():string => s.clone(); const g = f; f()"#,
            Some("moved"),
        ),
    ] {
        fs::write(
            file,
            format!("declare value():int {{ return 1 }}\ndeclare main() {{ var x = 1; {body} }}"),
        )
        .unwrap();
        compare_mir(exe, file, error);
    }
}

fn ownership_cases(exe: &Path, file: &Path) {
    for name in [
        "closure_tests",
        "function_tests",
        "mvp",
        "ownership",
        "ownership_flow",
        "ownership_rebind",
        "ownership_records",
        "heap",
        "contracts",
        "counter",
        "aggregates",
        "enums",
        "errors",
        "tests",
    ] {
        compare_mir(exe, Path::new(&format!("examples/{name}.parcel")), None);
    }
    let moved = Some("moved");
    let conflict = Some("conflicting");
    for (body, error) in [
        (
            "var a:List<int> = [1]; const r = a.borrow(0); a.push(2); show(ref r)",
            conflict,
        ),
        (
            "var a:List<int> = [1]; const r = a.borrow(0); show(ref r); a.push(2)",
            None,
        ),
        (
            "var a:List<int> = [1]; const r = ref a[0]; a.clear(); show(ref r)",
            conflict,
        ),
        (
            "var a = Box.new(1); const r = a.borrow(); a.set(2); show(ref r)",
            conflict,
        ),
        (
            "var a = Box.new(1); const r = a.borrow(); show(ref r); a.set(2)",
            None,
        ),
        (
            "var x = 1; const v:View<int> = view(ref x); x = 2; show(ref v.item)",
            conflict,
        ),
        (
            "var x = 1; const v = view(ref x); show(ref v.item); x = 2",
            None,
        ),
    ] {
        fs::write(file, format!("declare type View<@a,T> {{ item:ref @a T }}\ndeclare view<@a,T>(item:ref @a T):View<@a,T> {{ return View {{ item:ref item }} }}\ndeclare show(x:ref int) {{}}\ndeclare main() {{ {body} }}")).unwrap();
        compare_mir(exe, file, error);
    }
    for (body, error) in [
        ("const y = x; sink(x)", moved),
        ("sink(x); sink(x)", moved),
        ("const y = x.clone(); sink(x)", None),
        ("const a = [x, \"s\"]; const b = a; sink(a[0])", moved),
        ("const a = (x, 1); const b = a; sink(a.0)", moved),
        ("const a = (1, 2); const b = a; const c = a", None),
        ("const a = [x, \"s\"]; sink(a[0]); sink(a[1])", None),
        ("if flag { sink(x) }; sink(x)", moved),
        ("if flag {} else { sink(x) }; sink(x)", moved),
        ("if flag { sink(x); return }; sink(x)", None),
        ("if flag { sink(x) } else { sink(x) }", None),
        ("while flag { sink(x); continue }", moved),
        ("while flag { sink(x); x = \"b\" }", None),
        ("while flag { sink(x); break }; sink(x)", moved),
        ("const y = p.a; sink(p.b)", None),
        ("const y = p.a; const z = p", moved),
        ("const y = p.a; p.a = \"c\"; const z = p", None),
        ("const r = ref x; x = \"b\"; see(ref r)", conflict),
        ("const r = ref x; see(ref r); x = \"b\"", None),
        ("const r = ref mut x; see(ref x); see(ref r)", conflict),
        (
            "const r = ref x; const s = ref x; see(ref r); see(ref s)",
            None,
        ),
        ("both(ref x, ref mut x)", conflict),
        (
            "var r = ref x; while flag { const y = \"temp\"; r = ref y; break }; see(ref r)",
            conflict,
        ),
        ("const r = identity(ref x); sink(x); see(ref r)", conflict),
        ("const r = identity(ref x); see(ref r); sink(x)", None),
        (
            "const r = ref x; while flag { see(ref r); x = \"b\" }",
            conflict,
        ),
        ("both(ref p.a, ref mut p.b)", None),
        (
            "var r = ref x; if flag { r = ref p.a }; sink(x); see(ref r)",
            conflict,
        ),
        ("var r = ref x; r = ref p.a; sink(x); see(ref r)", None),
        ("var r = ref x; r = ref r; see(ref r); sink(x)", None),
        ("var r = ref x; sink(x); r = identity(ref r)", conflict),
        ("var r = ref x; sink(x); r = ref r", conflict),
        (
            "var r = ref x; r = identity(ref r); sink(x); see(ref r)",
            conflict,
        ),
        (
            "var r = ref mut x; r = exclusive(ref mut r); see(ref r); sink(x)",
            None,
        ),
        (
            "var r = ref mut x; sink(x); r = exclusive(ref mut r)",
            conflict,
        ),
        (
            "var r = ref x; if flag { sink(x) }; r = identity(ref r)",
            conflict,
        ),
        (
            "var r = ref x; while flag { r = identity(ref r); x = \"b\" }",
            conflict,
        ),
        (
            "var r = ref x; while flag { r = identity(ref r); see(ref r) }; sink(x)",
            None,
        ),
        (
            "var r = ref mut x; const c = ref mut r; r = ref mut p.a; r = \"new\"; see(ref c)",
            None,
        ),
        (
            "var r = ref mut x; const c = ref r; r = ref mut p.a; sink(x); see(ref c)",
            conflict,
        ),
        (
            "var r = ref mut x; const c = ref r; r = \"bad\"; r = ref mut p.a; see(ref c)",
            conflict,
        ),
        (
            "var r = ref mut x; const c = ref r; if flag { r = ref mut p.a }; r = \"bad\"; see(ref c)",
            conflict,
        ),
        (
            "var r = ref mut x; const c = ref r; while flag { r = ref mut p.a }; r = \"bad\"; see(ref c)",
            conflict,
        ),
        (
            "var r = ref mut x; const c = ref r; r = ref mut x; see(ref c)",
            conflict,
        ),
        (
            "var r = ref mut x; const c = ref r; r = ref mut r; r = \"bad\"; see(ref c)",
            conflict,
        ),
        (
            "const r = ref mut x; r = exclusive(ref mut p.a)",
            Some("immutable binding"),
        ),
        (
            "var r = ref mut x; r = identity(ref p.a)",
            Some("reference assignment mismatch"),
        ),
        (
            "var r = ref x; r = identity(ref p.a); sink(x); see(ref r)",
            None,
        ),
    ] {
        fs::write(
            file,
            format!(
                r#"declare type Pair {{ a:string; b:string }}
declare sink(s:string) {{}}
declare see(s:ref string) {{}}
declare identity(a:ref string):ref string {{ return a }}
declare exclusive(a:ref mut string):ref mut string {{ return ref mut a }}
declare both(a:ref string,b:ref mut string) {{}}
declare f(flag:boolean) {{ var x = "x"; var p = Pair {{ a:"a"; b:"b" }}; {body} }}
declare main() {{ f(true) }}"#
            ),
        )
        .unwrap();
        compare_mir(exe, file, error);
    }
    fs::write(
        file,
        "declare bad(x:ref int):ref int { const local = 1; return ref local }\ndeclare main() {}",
    )
    .unwrap();
    compare_mir(exe, file, Some("escaping"));
    for (body, error) in [
        ("const q = p; x = 3; show(ref q.b)", None),
        ("const q = p; x = 3; show(ref q.a)", Some("conflicting")),
        (
            "const q = p.clone(); x = 3; show(ref q.a)",
            Some("conflicting"),
        ),
        ("p = Pair { a:ref y; b:ref y }; x = 3; show(ref p.a)", None),
        (
            "p = Pair { a:ref y; b:ref y }; y = 3; show(ref p.a)",
            Some("conflicting"),
        ),
    ] {
        fs::write(file, format!("declare type Pair<@a,@b> {{ a:ref @a int; b:ref @b int }}\ndeclare show(x:ref int) {{}}\ndeclare main() {{ var x = 1; var y = 2; var p = Pair {{ a:ref x; b:ref y }}; {body} }}")).unwrap();
        compare_mir(exe, file, error);
    }
    for (bounds, error) in [
        ("@a:@b,@b:@c,@c", None),
        ("@a:@c,@c", None),
        ("@c:@a,@a", Some("violates input lifetime")),
        ("@a,@c", Some("violates input lifetime")),
        ("@a:@missing,@c", Some("undeclared lifetime")),
    ] {
        fs::write(file, format!("declare shorten<{bounds}>(x:ref @a int,y:ref @c int):ref @c int {{ return x }}\ndeclare main() {{}}")).unwrap();
        compare_mir(exe, file, error);
    }
    let nested = fs::read_to_string("examples/ownership_records.parcel").unwrap();
    for (before, after, error) in [
        (
            "io.println(pair.right)",
            "other = \"early\"; io.println(pair.right)",
            "conflicting",
        ),
        ("const key =", "var key =", "conflicting"),
        ("key:ref key", "key:ref other", "violates input lifetime"),
    ] {
        let mut program = nested.replace(before, after);
        if before == "const key =" {
            program = program.replace(
                "io.println(pair.left.key)",
                "key = \"early\"; io.println(pair.left.key)",
            );
        }
        fs::write(file, program).unwrap();
        compare_mir(exe, file, Some(error));
    }
}

fn specialization_cases(exe: &Path, file: &Path) {
    compare_mir(exe, Path::new("examples/generics.parcel"), None);
    for source in [
        r#"declare first<T>(x:(T,int)):T { return x.0 }
declare main(){const n=first(("a",1))}
"#,
        r#"declare first<T>(x:[T;2]):T { return x[0] }
declare main(){const n=first([1,2])}
"#,
        r#"declare type Wrap<T> { x:T }
declare get<T>(a:Wrap<T>):T { return a.x }
declare main(){const n=get(Wrap{x:42})}
"#,
        r#"declare missing<T>():Option<T> { return none }
declare main(){const x:Option<int> = missing()}
"#,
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
        r#"declare trait Read { declare read(ref self):int }
struct C { pub x:int }
impl Read for C { declare read(ref self):int { return self.x } }
struct Boxed<T:Read> { pub inner:T }
impl<T> Boxed<T> { declare pub get(ref self):int { return self.inner.read() } }
declare main(){const c=C{x:2}; const b=Boxed{inner:c}; const n=b.get()}
"#,
    ] {
        fs::write(file, source).unwrap();
        compare_mir(exe, file, None);
    }
    let requirement = "declare trait Read { declare read(self:ref Self):int }";
    for (declarations, body, error) in [
        ("declare class Bad:Read {}", "", Some("missing method")),
        (
            "declare class Bad:Read { declare read(self:ref Self):int { return 0 } }",
            "",
            Some("public method"),
        ),
        (
            "declare class Bad:Read { declare pub read(self:ref mut Self):int { return 0 } }",
            "",
            Some("matching trait"),
        ),
        (
            "declare class Bad:Read { declare pub read(self:ref Self):string { return \"bad\" } }",
            "",
            Some("matching trait"),
        ),
        ("declare f<T:Unknown>(x:T) {}", "", Some("unknown trait")),
        ("declare f<T,T>(x:T) {}", "", Some("duplicate or reserved")),
        (
            "struct A {}\nimpl Read for A { declare other(ref self) {} }",
            "",
            Some("not a member"),
        ),
        (
            "struct A {}\nimpl A { declare pub read(ref self):int {return 1} }\nimpl Read for A {}",
            "",
            Some("missing method"),
        ),
        (
            "struct A {}\nimpl Read for A { declare read(ref self):int {return 1} }\nimpl Read for A { declare read(ref self):int {return 2} }",
            "",
            Some("duplicate trait implementation"),
        ),
        (
            "declare f<T:Read>(x:T) {}",
            "f(1)",
            Some("does not implement trait"),
        ),
        (
            "declare type Holder<T:Read> { item:T }",
            "const h = Holder {item:1}",
            Some("does not implement trait"),
        ),
        (
            "declare f<T>(x:T) { const a = x; const b = x }",
            "f(1)",
            None,
        ),
        (
            "declare f<T>(x:T) { const a = x; const b = x }",
            "f(1); f(\"owner\")",
            Some("moved"),
        ),
        (
            "declare f<T>(x:T):T { return x+x }",
            "const n = f(true)",
            Some("invalid operands"),
        ),
        ("declare f<T>(x:T) { unresolved(x) }", "", None),
        (
            "declare f<T>(x:T) {}",
            "f<int,string>(1)",
            Some("expected 1 type arguments"),
        ),
        (
            "declare f<T>(x:T) {}",
            "f<Unknown>(1)",
            Some("unknown type"),
        ),
        ("declare f<T>(x:T) {}", "f<u8>(256)", Some("out of range")),
        ("declare f<T>() {}", "f()", Some("cannot infer")),
        (
            "declare repeat<T>(x:T,n:int):T { if n == 0 { return x }; return repeat<T>(x,n-1) }",
            "const a = repeat<u8>(1,2); const b = repeat(\"x\",3)",
            None,
        ),
        (
            "declare enum E<T> { V(x:T); Empty }",
            "const s=E.V(\"x\"); const t=s; const u=s",
            Some("moved"),
        ),
        (
            "declare enum E<T> { V(x:T); Empty }\ndeclare unwrap<T>(e:E<T>,fallback:T):T {match e {case E.V(x) {return x}; case E.Empty {return fallback}}}",
            "const a:E<string> = Empty; const b = unwrap(a,\"fallback\"); const c = unwrap(E<int>.V(1),2)",
            None,
        ),
        (
            "struct Holder<T> { pub data:T }\nimpl<T> Holder<T> { declare pub read(ref self):ref T { return ref self.data } }",
            "var h=Holder{data:1}; const x=h.read(); h.data=2; const y=x",
            Some("conflicting borrow"),
        ),
        (
            "declare type P<A,B>{a:A; b:B}",
            "const p=P<u8,string>{a:2;b:\"x\"};const n:u8=p.a",
            None,
        ),
    ] {
        fs::write(
            file,
            format!("{requirement}\n{declarations}\ndeclare main() {{ {body} }}"),
        )
        .unwrap();
        compare_mir(exe, file, error);
    }
}

fn module_cases(exe: &Path, dir: &Path) {
    for example in ["main", "imports"] {
        compare_mir(
            exe,
            Path::new(&format!("examples/modules/{example}.parcel")),
            None,
        );
    }
    let folder = dir.join("tools");
    fs::create_dir(&folder).unwrap();
    let entry = dir.join("entry.parcel");
    let a = folder.join("a.parcel");
    fs::write(&a, "declare hidden():int { return 1 }\npub declare value():int { return hidden() }\npub declare identity<T>(x:T):T { return x }\npub struct Point { pub x:int }\npub struct Secret { x:int }").unwrap();
    fs::write(
        folder.join("b.parcel"),
        "@bake(a)\ndeclare pub value():int { return a.value() }",
    )
    .unwrap();
    fs::write(
        &entry,
        r#"@bake("tools/" as t)
@bake(local.tools.a.{identity as copy, Point})
declare main() {
    const p:Point = Point { x:copy(t.a.value()) }
    const n = t.b.value() + p.x
}"#,
    )
    .unwrap();
    compare_mir(exe, &entry, None);
    fs::write(
        &entry,
        "@bake(local.tools.a.{value as read})\ndeclare main() { const f = read; const x = f() }",
    )
    .unwrap();
    compare_mir(exe, &entry, None);
    for (source, message) in [
        ("@bake(missing)\ndeclare main() {}", "module not found"),
        (
            "@bake(tools.a)\ndeclare main() { const s = a.Secret { x:1 } }",
            "private field",
        ),
        (
            "@bake(tools)\ndeclare main() { tools.value() }",
            "ambiguous export",
        ),
        (
            "@bake(tools.a)\ndeclare main() { a.hidden() }",
            "private export",
        ),
        (
            "@bake(tools.a.{hidden})\ndeclare main() {}",
            "private export",
        ),
        (
            "@bake(tools.a as x)\n@bake(tools.b as x)\ndeclare main() {}",
            "duplicate binding",
        ),
        ("@bake(tools.b)\ndeclare main() { a.value() }", "unknown"),
    ] {
        fs::write(&entry, source).unwrap();
        compare_mir(exe, &entry, Some(message));
    }
    fs::write(&a, "@bake(b)\npub declare value():int { return 2 }").unwrap();
    fs::write(&entry, "@bake(tools.a)\ndeclare main() {}").unwrap();
    compare_mir(exe, &entry, Some("import cycle"));
}
fn ffi_cases(exe: &Path, file: &Path) {
    for name in ["ffi", "ffi_out", "pointers"] {
        let source = format!("examples/{name}.parcel");
        analyze(exe, Path::new(&source), None);
        compare_mir(exe, Path::new(&source), None);
    }
    for (source, expected) in [
        (
            r#"declare extern "C" printf(fmt:cstr, x:i8, v:f32):i32 variadic(1)
declare main() { unsafe { printf(c"%d %.1f\n", -42, 1.5) } }"#,
            None,
        ),
        (
            r#"declare extern "C" update(p:Point):Point
declare type Point { x:i32; y:f64 }
declare main() { unsafe { const q = update(Point { x:1; y:2.0 }) } }"#,
            None,
        ),
        (
            r#"declare adjust(n:i32):i32 { return n + 1 }
declare main() { unsafe { const address:usize = c_callback(adjust) } }"#,
            None,
        ),
        (
            r#"declare extern "C" bad(s:string)
declare main() {}"#,
            Some("unsupported C ABI"),
        ),
        (
            r#"declare extern "C" bad(s:ref int)
declare main() {}"#,
            Some("unsupported C ABI"),
        ),
        (
            r#"declare extern "C" bad(s:i128)
declare main() {}"#,
            Some("unsupported C ABI"),
        ),
        (
            r#"struct Hidden { x:i32 }
declare extern "C" bad(s:Hidden)
declare main() {}"#,
            Some("unsupported C ABI"),
        ),
        (
            r#"declare extern "C" bad<T>(s:T)
declare main() {}"#,
            Some("cannot be generic"),
        ),
        (
            r#"declare extern "C" bad(n:i32) variadic(1)
declare main() {}"#,
            Some("variadic requires"),
        ),
        (
            r#"declare extern "C" parcel_bad()
declare main() {}"#,
            Some("reserved symbol"),
        ),
        (
            r#"declare extern "C" bad(p:ptr<mut string>)
declare main() {}"#,
            Some("pointer element"),
        ),
        (
            r#"declare extern "C" bad(p:ptr<mut ptr<mut cstr>>)
declare main() {}"#,
            Some("two levels"),
        ),
        (
            r#"declare bad(s:string) {}
declare main() { unsafe { const p = c_callback(bad) } }"#,
            Some("callback signature"),
        ),
    ] {
        fs::write(file, source).unwrap();
        compare_mir(exe, file, expected);
    }
    for (body, expected) in [
        ("const copy:ptr<const u8> = p; const same = p == copy", None),
        ("unsafe { unsafe { puts(p) }; const n = *p as int }", None),
        (
            "unsafe { const q = 0 as usize as ptr<mut cstr>; *q = p; const n = **q }",
            None,
        ),
        ("unsafe { puts(p) }; puts(p)", Some("unsafe block")),
        (
            "unsafe { const f = ():u8 => *p; f() }",
            Some("unsafe block"),
        ),
        ("const n = *p", Some("unsafe block")),
        ("*p = 1", Some("unsafe block")),
        ("const q = ptr_offset(p, 1)", Some("unsafe block")),
        ("const n = p as usize", Some("unsafe block")),
        ("const n = c_callback(main)", Some("unsafe block")),
        ("unsafe { *p = 0 }", Some("const pointer")),
        ("unsafe { const n = *42 }", Some("raw pointer")),
        (
            "unsafe { const q = ptr_offset(p, -1) }",
            Some("out of range"),
        ),
        (
            "unsafe { const q = p as ptr<mut u8>; *q = true }",
            Some("expected u8"),
        ),
        (
            "unsafe { const q = p as string }",
            Some("pointer conversion"),
        ),
        (r#"unsafe { puts("owned") }"#, Some("expected cstr")),
        (
            r#"const s = "x"; unsafe { const t = s }; const u = s"#,
            Some("moved"),
        ),
        (
            "var x = 0; const r = ref x; unsafe { x = 2 }; const y = r",
            Some("conflicting"),
        ),
    ] {
        fs::write(file, format!("declare extern \"C\" puts(s:cstr):i32\ndeclare main() {{ const p = c\"abc\"; {body} }}")).unwrap();
        compare_mir(exe, file, expected);
    }
    let native = file.with_file_name("native.parcel");
    fs::write(
        &native,
        r#"extern "C" { pub declare increment(x:i32):i32; declare hidden() }"#,
    )
    .unwrap();
    fs::write(
        file,
        "@bake(native)\ndeclare main() { unsafe { const n = native.increment(1) } }",
    )
    .unwrap();
    compare_mir(exe, file, None);
    let imports = Command::new(exe)
        .env("PARCEL_SOURCE", file)
        .env("PARCEL_FFI", "1")
        .env_remove("PARCEL_MIR")
        .env_remove("PARCEL_AST_ONLY")
        .output()
        .unwrap();
    assert!(imports.status.success());
    assert!(
        String::from_utf8(imports.stdout)
            .unwrap()
            .contains(" increment - (i32):i32")
    );

    fs::write(
        file,
        "@bake(native)\ndeclare main() { unsafe { native.hidden() } }",
    )
    .unwrap();
    compare_mir(exe, file, Some("private export"));
}

fn standard_cases(exe: &Path, file: &Path) {
    for (source, expected) in [
        (
            r#"@bake(std.bytes.{from_utf8 as encode})
@bake(std.bytes as b)
declare main() { const s = "abc"; const data = encode(ref s); const text = b.to_utf8(ref data) }"#,
            None,
        ),
        (
            "@bake(std.fs)\ndeclare main() { fs.kind(1) }",
            Some("expected string"),
        ),
        (
            "@bake(std.bytes)\ndeclare main() { bytes.copy_in() }",
            Some("private export"),
        ),
        (
            "@bake(std.path)\ndeclare main() { path.part() }",
            Some("private export"),
        ),
        (
            "@bake(std.env)\ndeclare main() { const p = string_data() }",
            Some("unknown function"),
        ),
        (
            r#"@bake(std.bytes)
declare main() { const s = "hi"; const data = bytes.from_utf8(ref s); const other = data; bytes.to_utf8(ref data) }"#,
            Some("moved"),
        ),
        (
            r#"@bake(std.bytes)
declare main() { var data:List<u8> = [1]; const r = data.borrow(0); bytes.push_u16_le(ref mut data, 2); const x = r }"#,
            Some("conflicting"),
        ),
    ] {
        fs::write(file, source).unwrap();
        compare_mir(exe, file, expected);
    }

    // A replacement library exercises real body checking and helper spans
    // without modifying the shipped sources or the process environment.
    let root = file.parent().unwrap().join("bundle");
    fs::create_dir(&root).unwrap();
    fs::write(file, "@bake(std.env)\ndeclare main() {}").unwrap();
    fs::write(
        root.join("env.parcel"),
        "declare pub read():int { return helper() }",
    )
    .unwrap();
    fs::write(
        root.join("valid_text.parcel"),
        "declare helper():int { return true }",
    )
    .unwrap();
    let output = Command::new(exe)
        .env("PARCEL_SOURCE", file)
        .env("PARCEL_STDLIB", &root)
        .env("PARCEL_MIR", "1")
        .env_remove("PARCEL_AST_ONLY")
        .output()
        .unwrap();
    assert!(output.status.success());
    let dump = String::from_utf8(output.stdout).unwrap();
    assert!(
        dump.starts_with("Error 30 34 ")
            && dump.contains("valid_text.parcel")
            && dump.contains("expected int"),
        "{dump}"
    );
}
