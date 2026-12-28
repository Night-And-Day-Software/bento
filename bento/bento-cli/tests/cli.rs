use std::{
    fs,
    process::{Command, Output},
};

fn bento() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bento"))
}

fn invoke(action: &str, source: &str) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.b");
    fs::write(&path, source).unwrap();
    bento().arg(action).arg(path).output().unwrap()
}

#[test]
fn linked_mvp_runs_without_source() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("input.b");
    fs::write(&source, include_str!("../../../examples/mvp.b")).unwrap();
    let exe = dir.path().join("output");
    assert!(
        bento()
            .arg("build")
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    fs::remove_file(source).unwrap();
    let result = Command::new(exe).output().unwrap();
    assert!(result.status.success());
    assert_eq!(result.stdout, b"35\n");
}

#[test]
fn forward_calls_and_reassignment() {
    let result = invoke(
        "run",
        r#"@bake(std.io)
declare main() {
    var a:int = 7; const b = a
    a = twice(a + 1) -- b retains its earlier value
    a += b
    show(a)
    io.println(twice(twice(b)))
}
declare show(n:int) { io.println(n) }
declare twice(n:int):int { return n + n }
"#,
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"23\n28\n");
}

#[test]
fn check_rejects_invalid_programs() {
    for (source, message) in [
        (
            "declare main() { const x = 1; x += 2 }",
            "immutable binding",
        ),
        ("declare main() { var x = y }", "unknown binding"),
        ("declare main() { io.println(1) }", "requires @bake"),
        ("declare main() { main(1) }", "expects 0 arguments"),
        ("declare main() { const n = main() }", "returns void"),
        ("declare main() { var x = 1 var y = 2 }", "unexpected"),
        (
            "declare main() { const n = 9223372036854775808 }",
            "out-of-range",
        ),
        ("declare main() {}\ndeclare f():int {}", "missing return"),
        ("declare main() {}\ndeclare main() {}", "duplicate function"),
        ("declare main() {", "unexpected"),
        ("", "missing main"),
    ] {
        let output = invoke("check", source);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && stderr.contains(message) && stderr.contains("test.b"),
            "{source}: {stderr}"
        );
    }
}

#[test]
fn check_does_not_need_a_linker() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("empty.b");
    fs::write(&src, "declare main() {\n}\n").unwrap();
    assert!(
        bento()
            .env("CC", "missing-cc")
            .arg("check")
            .arg(src)
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn ownership_example() {
    let result = invoke("run", include_str!("../../../examples/ownership.b"));
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"Hello\nHello\n11\nHello\nHello\n");
}

#[test]
fn owned_returns_reinitialization_and_reborrowing() {
    let result = invoke(
        "run",
        r#"@bake(std.io)
declare identity(s:string):string { return s }
declare replace(s:ref mut string) { s = "世界" }
declare forward(s:ref mut string) { replace(ref mut s) }
declare both(a:ref string, b:ref string) { io.println(a); io.println(b) }
declare main() {
    var s:string = "first"
    const t = identity(s)
    s = t.clone()
    forward(ref mut s)
    both(ref s, ref s)
    io.println(t)
    s = identity(s)
    io.println(move s)
    identity("unused")
    io.println(identity("temporary"))
}"#,
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        "世界\n世界\nfirst\n世界\ntemporary\n".as_bytes()
    );
}

#[test]
fn invalid_moves_and_borrows_fail_during_check() {
    for (body, diagnostic) in [
        ("const t = s; io.println(s)", "use of moved"),
        ("consume(s); consume(s)", "use of moved"),
        ("io.println(move s); const t = s.clone()", "use of moved"),
        ("consume(s); inspect(ref s)", "use of moved"),
        ("mix(ref s, ref mut s)", "conflicting access"),
        ("twice(ref mut s, ref mut s)", "conflicting access"),
        ("take(ref s, s)", "conflicting access"),
        ("nested(ref mut s, size(ref s))", "conflicting access"),
        ("const t = s; change(ref mut t)", "mutably borrow immutable"),
        ("inspect(ref mut s)", "borrow mode"),
        ("inspect(s)", "explicit reference"),
        (
            "const t = ref s; consume(s); io.println(t)",
            "conflicting access",
        ),
        ("s = 1", "expected string"),
        ("s += s", "expected int"),
        ("const x:int = s", "expected int"),
        ("change(ref mut n)", "expected string"),
    ] {
        let program = format!(
            r#"@bake(std.io)
declare consume(x:string) {{}}
declare inspect(x:ref string) {{}}
declare change(x:ref mut string) {{}}
declare mix(x:ref string,y:ref mut string) {{}}
declare twice(x:ref mut string,y:ref mut string) {{}}
declare take(x:ref string,y:string) {{}}
declare size(x:ref string):int {{ return 1 }}
declare nested(x:ref mut string,n:int) {{}}
declare main() {{ var s = "abc"; var n = 3; {body} }}"#
        );
        let result = invoke("check", &program);
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            !result.status.success() && error.contains(diagnostic),
            "{body}: {error}"
        );
    }
}

#[test]
fn borrowed_values_cannot_escape() {
    for source in [
        "declare bad(s:ref string):string { return s }",
        "declare bad(s:ref mut string) { const stolen = move s }",
    ] {
        let result = invoke("check", &format!("{source}\ndeclare main() {{}}"));
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("cannot move out of borrowed"));
    }
}

#[test]
fn runtime_prints_scalars_and_independent_utf8_clones() {
    let result = invoke(
        "run",
        r#"@bake(std.io)
declare main() {
    io.println(0)
    io.println(9223372036854775807)
    io.println(true)
    io.println(false)
    var text = "Bento 🍱 100%"
    const copy = text.clone()
    text = ""
    io.println(text)
    io.println(copy)
}"#,
    );
    assert!(result.status.success(), "{result:?}");
    assert_eq!(
        result.stdout,
        "0\n9223372036854775807\ntrue\nfalse\n\nBento 🍱 100%\n".as_bytes()
    );
}
