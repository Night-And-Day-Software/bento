use std::{fs, path::Path, process::Command};

fn check(exe: &Path, file: &Path, valid: bool) -> String {
    let source = fs::read_to_string(file).unwrap();
    let reference = parcel::parser::parse_at(&source, 0);
    assert_eq!(
        reference.is_ok(),
        valid,
        "Rust: {file:?} {:?}",
        reference.err()
    );
    let run = Command::new(exe)
        .env("PARCEL_SOURCE", file)
        .output()
        .unwrap();
    assert!(run.status.success(), "{file:?} {run:?}");
    let tree = String::from_utf8(run.stdout).unwrap();
    if !valid {
        assert!(tree.starts_with("Error "), "accepted {source}");
        return tree;
    }
    assert!(!tree.starts_with("Error "), "{file:?}: {tree}");
    // Reduce each postorder subtree to its root, checking that child spans
    // are ordered, disjoint and contained by their parent.
    let mut stack: Vec<(usize, usize, usize)> = vec![];
    for (index, line) in tree.lines().enumerate() {
        let mut fields = line.split_whitespace();
        let kind = fields.next().unwrap();
        let mut number = || fields.next().unwrap().parse::<usize>().unwrap();
        let (start, end, first) = (number(), number(), number());
        assert!(
            source.get(start..end).is_some() && first <= index,
            "{file:?} {line}"
        );
        let mut right = end;
        let mut left = index;
        while left > first {
            let (child, a, b) = stack.pop().unwrap();
            assert!(
                child >= first && start <= a && b <= right,
                "{file:?} {line} {a}..{b}"
            );
            left = child;
            right = a;
        }
        if kind == "Module" {
            assert_eq!(first, 0);
        }
        stack.push((first, start, end));
    }
    assert_eq!(stack.len(), 1);
    assert!(tree.lines().last().unwrap().starts_with("Module "));
    tree
}

fn corpus(exe: &Path, root: &Path) {
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            corpus(exe, &path);
        } else if path.extension().is_some_and(|ext| ext == "parcel")
            && !path.ends_with("package.parcel")
        {
            check(exe, &path, true);
        }
    }
}

#[test]
fn bootstrap_parser() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir
        .path()
        .join("parser")
        .with_extension(std::env::consts::EXE_EXTENSION);
    assert!(
        Command::new(env!("CARGO_BIN_EXE_parcel"))
            .args(["build", "compiler/drivers/parse.parcel", "-o"])
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    for root in ["compiler", "examples", "std"] {
        corpus(&exe, Path::new(root));
    }
    let file = dir.path().join("case.parcel");
    for source in [
        "",
        "declare f(){ return 1 + 2 * 3 - 4 }",
        "declare f(){ var x:List<List<int>>=y; return x.0.1 >> 2 >= 1 }",
        "declare f(){ return \"é {a + b * 2:04}\" }",
        "declare f(){ return a < b && c > d }",
    ] {
        fs::write(&file, source).unwrap();
        check(&exe, &file, true);
    }
    for source in [
        "declare f( {",
        "declare f(){ return 1 + }",
        "declare f(){ x = }",
        "declare f(){ const x = 3 var y = 4 }",
        "declare f(){ if true {",
        "declare f(){ return \"é {x +}\" }",
        "declare f(){ return \"bad\\q\" }",
        "declare f(){ return a[0 }",
        "declare f(){ 1 = 2 }",
        "declare f(){ % }",
        "declare f(){ return (1,2 }",
        "declare f(){ --[",
        "@bake(std.)",
        "declare f(){}\n@bake(std.io)",
        "declare f(xs:[int]){}",
        "declare enum Empty {}",
        "extern \"unsupported\" { declare f() }",
    ] {
        fs::write(&file, source).unwrap();
        check(&exe, &file, false);
    }
}
