use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn invoke(action: &str, path: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_parcel"))
        .arg(action)
        .arg(path)
        .current_dir(path.parent().unwrap())
        .output()
        .unwrap()
}

#[test]
fn native_heap_examples() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let out = invoke("run", &examples.join("heap.parcel"));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"Parcel\nhello\n11\n4\n3\n");
    let tests = invoke("test", &examples.join("heap_tests.parcel"));
    assert!(tests.status.success(), "{tests:?}");
    assert!(String::from_utf8_lossy(&tests.stdout).contains("5 passed, 0 failed"));
}

#[test]
fn heap_ownership_and_types() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("invalid.parcel");
    for (body, expected) in [
        (
            "const b=Box.new(1); const x=b; const n=b.get()",
            "use of moved binding 'b'",
        ),
        (
            "const s=\"text\"; const b=Box.new(s); const t=s",
            "use of moved binding 's'",
        ),
        (
            "var a=List<int>.new(); const b=a; a.push(1)",
            "use of moved binding 'a'",
        ),
        (
            "const a=List<int>.new(); a.push(1)",
            "cannot mutably borrow immutable",
        ),
        (
            "var a=List<int>.new(); a.push(\"text\")",
            "expected int, found string",
        ),
        (
            "var a:List<int>=[1]; const x=a.borrow(0); a.push(3); const y=x",
            "conflicting access",
        ),
        (
            "var a:List<int>=[1]; const x=ref mut a[0]; a.clear(); x+=1",
            "conflicting access",
        ),
        (
            "var b=Box.new(1); const x=b.borrow(); b.set(2); const y=x",
            "conflicting access",
        ),
        ("const b=Box.new(1); const x=b.storage", "unknown field"),
        ("const a=List.new()", "cannot infer type parameter"),
        ("const a=List<View>.new()", "heap elements must be owned"),
        (
            "const a=List<Guard>.new()",
            "cannot contain custom destructors",
        ),
    ] {
        fs::write(&path,format!("declare type View {{ x:ref int }}\ndeclare class Guard {{ x:int; declare drop(self:ref mut Self) {{}} }}\ndeclare main() {{ {body} }}")).unwrap();
        for action in ["check", "build"] {
            let out = invoke(action, &path);
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(
                !out.status.success() && stderr.contains(expected),
                "{body}: {stderr}"
            );
        }
    }
}

#[test]
fn invalid_indices_abort_at_runtime() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bounds.parcel");
    for op in ["a.set(-1, 0)", "const x = a[1]", "const x = a.borrow(2)"] {
        fs::write(
            &path,
            format!("declare main() {{ var a:List<int> = [42]; {op} }}"),
        )
        .unwrap();
        let out = invoke("build", &path);
        assert!(out.status.success(), "{out:?}");
        let out = Command::new(path.with_extension(std::env::consts::EXE_EXTENSION))
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(!out.status.success());
    }
}

#[test]
fn shared_prelude_across_modules() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.parcel");
    fs::write(
        dir.path().join("values.parcel"),
        "declare pub make<T>(value:T):List<Box<T>> { return [Box.new(value)] }",
    )
    .unwrap();
    fs::write(&path,"@bake(values)\n@bake(std.io)\ndeclare main() { const a:List<Box<string>> = values.make(\"ok\"); const b = a.get(0); io.println(b.into_inner()) }").unwrap();
    let out = invoke("run", &path);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"ok\n");
}
