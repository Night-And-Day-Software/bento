use std::{fs, process::Command};

const KELDRO: &str = env!("CARGO_BIN_EXE_keldro");

#[test]
fn bundled_suites() {
    for suite in ["examples/collections_tests.b", "examples/system_tests.b"] {
        let output = Command::new(KELDRO).args(["test", suite]).output().unwrap();
        assert!(output.status.success(), "{output:?}");
    }
}

#[cfg(unix)]
#[test]
fn child_arguments_environment_and_status() {
    use std::{
        ffi::OsStr,
        os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    };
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
        let output = Command::new(KELDRO)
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
    const name = "KELDRO_TEST_VALUE"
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
            .env("KELDRO_TEST_VALUE", value)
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
    let output = Command::new(KELDRO)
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

#[test]
fn live_iterator_prevents_structural_mutation() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.b");
    for (method, advance) in [
        ("values_mut", "advance"),
        ("entries", "next"),
        ("keys", "next"),
    ] {
        fs::write(
            &source,
            format!(
                r#"
@bake(std.collections.{{Map}})
declare main() {{
    var m = Map<int,int>.new()
    m.insert(1, 1)
    var it = m.{method}()
    m.clear()
    it.{advance}()
}}"#
            ),
        )
        .unwrap();
        let output = Command::new(KELDRO)
            .arg("check")
            .arg(&source)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("borrowed binding"),
            "{output:?}"
        );
    }
}

#[test]
fn native_argument_quoting_and_paths() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("args.c"),
        r#"
#include <string.h>
int main(int argc, char **argv) {
    return argc == 5 && !strcmp(argv[1], "") && !strcmp(argv[2], "a b")
        && !strcmp(argv[3], "a\"b") && !strcmp(argv[4], "tail\\") ? 42 : 1;
}
"#,
    )
    .unwrap();
    let status = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .current_dir(root)
        .args(["args.c", "-o", "child program.exe"])
        .status()
        .unwrap();
    assert!(status.success());
    let paths = if cfg!(windows) {
        r#"assert(path.is_absolute(ref name))
        assert_eq(path.parent(ref name), "C:\\")
        assert_eq(path.file_name(ref name), "file.txt")"#
    } else {
        r#"assert(!path.is_absolute(ref name))
        assert_eq(path.file_name(ref name), "C:\\file.txt")"#
    };
    fs::write(
        root.join("main.b"),
        format!(
            r#"
@bake(std.path)
@bake(std.process)
@bake(std.result)
declare test "host paths and arguments" {{
    const name = "C:\\file.txt"
    {paths}
    const program = "./child program.exe"
    const args:List<string> = ["", "a b", "a\"b", "tail\\"]
    assert_eq(result.unwrap_or(process.run(ref program, ref args), 0), 42)
}}"#
        ),
    )
    .unwrap();
    let output = Command::new(KELDRO)
        .current_dir(root)
        .args(["test", "main.b"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}
