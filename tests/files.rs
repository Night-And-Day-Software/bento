use std::{fs, process::Command};

#[test]
fn bundled_files_examples() {
    for (action, source) in [
        ("run", "examples/files.parcel"),
        ("test", "examples/files_tests.parcel"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_parcel"))
            .args([action, source])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        if action == "run" {
            assert_eq!(
                output.stdout,
                format!("{}\n", include_str!("../examples/mvp.parcel")).as_bytes()
            );
        }
    }
}

#[test]
fn native_filesystem_operations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let large = format!("{}🌍{}", "x".repeat(4095), "a".repeat(5000));
    fs::write(root.join("large"), &large).unwrap();
    for (i, bytes) in [
        b"a\0b".as_slice(),
        b"\xc0\x80",
        b"\xe0\x80\x80",
        b"\xed\xa0\x80",
        b"\xf4\x90\x80\x80",
        b"\xf0\x9f",
        b"\xe2xx",
    ]
    .iter()
    .enumerate()
    {
        fs::write(root.join(format!("bad{i}")), bytes).unwrap();
    }
    fs::write(
        root.join("main.parcel"),
        r#"
@bake(std.fs as files)
@bake(std.path.{join})
@bake(std.result as results)
@bake(std.test.{assert, assert_eq})
@bake(std.io)

declare main() {
    const dir = "data"
    const leaf = "文.txt"
    const name = join(ref dir, ref leaf)
    const moved = "renamed"
    const word = "café"
    const empty = ""
    assert(results.unwrap_or(files.create_dir(ref dir), false))
    assert(!results.unwrap_or(files.create_dir(ref dir), false))
    assert_eq(results.unwrap_or(files.write(ref name, ref word), -1), 5)
    assert_eq(results.unwrap_or(files.append(ref name, ref word), -1), 5)
    assert_eq(results.unwrap_or(files.read_to_string(ref name), "failed"), "cafécafé")
    assert(!results.unwrap_or(files.remove_dir(ref dir), false))
    assert(!results.unwrap_or(files.remove_file(ref dir), false))
    assert(results.unwrap_or(files.move_file(ref name, ref moved), false))
    assert(!files.exists(ref name))
    assert(files.exists(ref moved))
    assert_eq(results.unwrap_or(files.write(ref moved, ref empty), -1), 0)
    assert_eq(results.unwrap_or(files.read_to_string(ref moved), "failed"), "")
    assert(results.unwrap_or(files.remove_file(ref moved), false))
    assert(results.unwrap_or(files.remove_dir(ref dir), false))
    const large = "large"
    io.println(results.unwrap_or(files.read_to_string(ref large), "failed"))
    var i = 0
    while i < 7 {
        const bad = "bad{i}"
        const value = files.read_to_string(ref bad)
        assert(results.is_err(ref value))
        i += 1
    }
}
"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_parcel"))
        .current_dir(root)
        .args(["run", "main.parcel"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let newline = if cfg!(windows) { "\r\n" } else { "\n" };
    assert_eq!(out.stdout, format!("{large}{newline}").as_bytes());
    assert!(!root.join("data").exists());
    assert!(!root.join("renamed").exists());
}

#[test]
fn private_helpers_and_borrow_checks() {
    let dir = tempfile::tempdir().unwrap();
    for (body, message) in [
        ("fs.valid_text(c\"x\", 1)", "private declaration"),
        (
            "const p=\"x\"; const moved=p; fs.exists(ref p)",
            "moved binding",
        ),
        ("const p=1; path.parent(ref p)", "expected"),
    ] {
        fs::write(
            dir.path().join("bad.parcel"),
            format!("@bake(std.fs)\n@bake(std.path)\ndeclare main() {{ {body} }}"),
        )
        .unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_parcel"))
            .current_dir(dir.path())
            .args(["check", "bad.parcel"])
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && error.contains(message), "{error}");
    }
}
