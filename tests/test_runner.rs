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

fn success(out: Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn named_and_anonymous_without_main() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/tests.parcel");
    success(invoke("check", &path));
    let output = success(invoke("test", &path));
    assert!(output.contains("test line 5 ... ok"));
    assert!(output.contains("test addition works ... ok"));
    assert!(output.contains("2 passed, 0 failed"));
    assert!(!invoke("run", &path).status.success());
}

#[test]
fn isolates_failures_and_skips_main() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("suite.parcel");
    fs::write(
        &path,
        r#"declare main() { panic("ran main") }
declare test "first" { assert(false) }
declare test "second" { panic("intentional panic") }
declare test "last" { assert(true) }"#,
    )
    .unwrap();
    let out = invoke("test", &path);
    assert_eq!(out.status.code(), Some(1));
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("assertion failed") && stderr.contains("intentional panic"),
        "{stderr}"
    );
    assert!(!stderr.contains("ran main"));
    assert!(stdout.contains("test first ... FAILED"));
    assert!(stdout.contains("test second ... FAILED"));
    assert!(stdout.contains("test last ... ok"));
    assert!(stdout.contains("1 passed, 2 failed"));
}

#[test]
fn checks_ownership_but_excludes_test_bodies_from_production() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("suite.parcel");
    fs::write(
        &path,
        r#"@bake(std.io)
declare main() { io.println(35) }
declare test { const x = "hello"; const y = move x; io.println(x) }"#,
    )
    .unwrap();
    for action in ["check", "test"] {
        let out = invoke(action, &path);
        assert!(!out.status.success());
        let error = String::from_utf8(out.stderr).unwrap();
        assert!(
            error.contains("use of moved binding 'x'") && error.contains("suite.parcel:3"),
            "{error}"
        );
    }
    assert_eq!(success(invoke("run", &path)), "35\n");
}

#[test]
fn entry_tests_see_private_helpers_and_imports() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("suite.parcel");
    fs::write(
        dir.path().join("lib.parcel"),
        r#"declare pub value():int { return 42 }
declare test { panic("dependency test") }"#,
    )
    .unwrap();
    fs::write(
        &path,
        r#"@bake("lib.parcel")
@bake(std.test as checks)
declare test():int { return lib.value() }
declare test "value" { checks.assert_eq(test(), 42); assert(true) }"#,
    )
    .unwrap();
    assert!(success(invoke("test", &path)).contains("1 passed, 0 failed"));
}

#[test]
fn empty_suite_and_malformed_declarations() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("suite.parcel");
    fs::write(&path, "declare main() {}").unwrap();
    assert!(success(invoke("test", &path)).contains("0 passed, 0 failed"));
    for source in [
        "declare pub test {}",
        "declare test 42 {}",
        "declare test { assert(true)",
    ] {
        fs::write(&path, source).unwrap();
        assert!(!invoke("test", &path).status.success(), "{source}");
    }
}
