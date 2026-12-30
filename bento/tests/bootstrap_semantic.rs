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
