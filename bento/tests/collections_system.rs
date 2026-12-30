use std::{ffi::OsStr, fs, os::unix::ffi::OsStrExt, process::Command};

const BENTO: &str = env!("CARGO_BIN_EXE_bento");

#[test]
fn bundled_suites() {
    for suite in ["examples/collections_tests.b", "examples/system_tests.b"] {
        let output = Command::new(BENTO).args(["test", suite]).output().unwrap();
        assert!(output.status.success(), "{output:?}");
    }
}

#[test]
fn child_arguments_environment_and_status() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("check-args");
    fs::write(
        &script,
        r#"#!/bin/sh
[ "$#" = 2 ] && [ "$1" = "two words" ] && [ "$2" = '$HOME' ]
"#,
    )
    .unwrap();
    fs::set_permissions(script, fs::Permissions::from_mode(0o755)).unwrap();
    let run = |name: &str, source: &str| {
        fs::write(dir.path().join("main.b"), source).unwrap();
        let output = Command::new(BENTO)
            .current_dir(dir.path())
            .args(["build", "main.b", "-o", name])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    run(
        "child",
        r#"
@bake(std.process)
@bake(std.env)
@bake(std.option)
@bake(std.io)
declare main() {
    const name = "BENTO_TEST_VALUE"
    io.println(option.unwrap_or(env.get(ref name), "missing"))
    process.exit_with(23)
}"#,
    );
    run(
        "parent",
        r#"
@bake(std.process)
@bake(std.result)
@bake(std.io)
declare main() {
    const path = "./child"
    const args:List<string> = ["two words", "$HOME"]
    io.println(result.unwrap_or(process.run(ref path, ref args), -1))
    const script = "./check-args"
    io.println(result.unwrap_or(process.run(ref script, ref args), -1))
    const missing = "./no-such-child"
    io.println(result.unwrap_or(process.run(ref missing, ref args), -1))
}"#,
    );
    for (value, expected) in [
        (OsStr::new("café"), "café"),
        (OsStr::from_bytes(b"\xff"), "missing"),
    ] {
        let output = Command::new(dir.path().join("parent"))
            .current_dir(dir.path())
            .env("BENTO_TEST_VALUE", value)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            output.stdout,
            format!("{expected}\n23\n0\n127\n").as_bytes()
        );
    }
}

#[test]
fn insertion_moves_owned_values() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.b");
    fs::write(
        &source,
        r#"
@bake(std.collections.{Map})
@bake(std.io)
declare main() {
    var table = Map<int,string>.new()
    const value = "owned"
    table.insert(1, value)
    io.println(value)
}"#,
    )
    .unwrap();
    let output = Command::new(BENTO)
        .arg("check")
        .arg(source)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("use of moved binding 'value'"),
        "{output:?}"
    );
}
