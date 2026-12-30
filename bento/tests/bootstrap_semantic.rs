use std::{fs, path::Path, process::Command};

fn analyze(exe: &Path, file: &Path, error: Option<&str>) {
    let source = fs::read_to_string(file).unwrap();
    let rust = Command::new(env!("CARGO_BIN_EXE_bento"))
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
        .env("BENTO_SOURCE", file)
        .env_remove("BENTO_AST_ONLY")
        .env_remove("BENTO_MIR")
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
        if path.extension().is_none_or(|ext| ext != "b") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        let output = Command::new(exe)
            .env("BENTO_SOURCE", &path)
            .env("BENTO_AST_ONLY", "1")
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
        Command::new(env!("CARGO_BIN_EXE_bento"))
            .args(["build", "bootstrap/check.b", "-o"])
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    for root in ["examples", "libraries", "bootstrap"] {
        verify_lowering(&exe, Path::new(root));
    }
    for name in [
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
        analyze(&exe, Path::new(&format!("examples/{name}.b")), None);
    }
    let path = dir.path().join("case.b");
    ownership_cases(&exe, &path);
    fs::write(
        &path,
        "declare main() { const n = twice(3) }\ndeclare twice(x:int):int { return x * 2 }",
    )
    .unwrap();
    analyze(&exe, &path, None);
    for body in [
        "var x:int; if true { x = 1 } else { x = 2 }; const y = x",
        "const x = 1 + 2 * 3; const y = x > 3 && true",
        "var x = 2; while x > 0 { x -= 1 }",
        "const lo:i8 = -128; const hi:u8 = 255",
        "const n:i128 = -170141183460469231731687303715884105728",
        "const pair = (42, true); const b:boolean = pair.1",
    ] {
        fs::write(&path, format!("declare main() {{ {body} }}")).unwrap();
        analyze(&exe, &path, None);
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
        analyze(&exe, &path, Some(message));
    }
}

fn compare_mir(exe: &Path, file: &Path, expected: Option<&str>) {
    let source = fs::read_to_string(file).unwrap();
    let rust = Command::new(env!("CARGO_BIN_EXE_bento"))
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
        .env("BENTO_SOURCE", file)
        .env_remove("BENTO_AST_ONLY")
        .env("BENTO_MIR", "1")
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

fn ownership_cases(exe: &Path, file: &Path) {
    for name in [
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
        compare_mir(exe, Path::new(&format!("examples/{name}.b")), None);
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
    ] {
        fs::write(
            file,
            format!(
                r#"declare type Pair {{ a:string; b:string }}
declare sink(s:string) {{}}
declare see(s:ref string) {{}}
declare identity(a:ref string):ref string {{ return a }}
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
    let nested = fs::read_to_string("examples/ownership_records.b").unwrap();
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
