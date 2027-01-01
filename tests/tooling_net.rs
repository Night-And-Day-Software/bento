use std::{fs, process::Command};

fn parcel() -> Command {
    Command::new(env!("CARGO_BIN_EXE_parcel"))
}

#[test]
fn format_and_document() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("api.parcel");
    let original = "--- Compare <tags> & text\ndeclare pub label():string{\nconst s=\"{1+2}\" -- }\nreturn s\n}\n";
    fs::write(&path, original).unwrap();
    let check = || {
        parcel()
            .args(["fmt", "--check"])
            .arg(&path)
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(!check());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    assert!(parcel().arg("fmt").arg(&path).status().unwrap().success());
    assert!(check());
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .contains("    const s = \"{1+2}\" -- }")
    );
    assert!(parcel().arg("doc").arg(&path).status().unwrap().success());
    let html = fs::read_to_string(path.with_extension("html")).unwrap();
    assert!(html.contains("Compare &lt;tags&gt; &amp; text"));
    assert!(html.contains("declare pub label():string"));
    assert!(!html.contains("return s"));
}

#[test]
fn emit_stages_and_benchmark() {
    for (kind, needle) in [
        ("ast", "Program"),
        ("hir", "Function"),
        ("mir", "Print"),
        ("clif", "block0"),
    ] {
        let result = parcel()
            .args(["emit", "examples/mvp.parcel", "--kind", kind])
            .output()
            .unwrap();
        assert!(result.status.success(), "{:?}", result);
        assert!(String::from_utf8_lossy(&result.stdout).contains(needle));
    }
    let result = parcel()
        .args(["bench", "examples/mvp.parcel", "--iterations", "2"])
        .output()
        .unwrap();
    assert!(result.status.success(), "{:?}", result);
    assert!(String::from_utf8_lossy(&result.stdout).contains("2 runs, mean"));
    assert!(
        !parcel()
            .args(["bench", "examples/mvp.parcel", "--iterations", "0"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn sockets_are_unique() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("socket.parcel");
    for (body, message) in [
        ("const other = s.clone()", "cannot clone a socket owner"),
        (
            "const box = Holder { item:s }; const other = box.clone()",
            "cannot clone a socket owner",
        ),
        ("const other = s; s.is_open()", "use of moved"),
    ] {
        fs::write(
            &path,
            format!(
                r#"@bake(std.net)
declare type Holder {{ item:net.UdpSocket }}
declare main() {{
    const host = "127.0.0.1"
    const s = net.UdpSocket.bind(ref host, 0)
    {body}
}}"#
            ),
        )
        .unwrap();
        let result = parcel().arg("check").arg(&path).output().unwrap();
        let err = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success() && err.contains(message), "{err}");
    }
}

#[test]
fn package_format_checks_each_source_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("sample");
    assert!(
        parcel()
            .arg("new")
            .arg(&project)
            .status()
            .unwrap()
            .success()
    );
    fs::create_dir_all(project.join("tests")).unwrap();
    let suite = project.join("tests/sample.parcel");
    let source = "declare test{\nassert(true)\n}\n";
    fs::write(&suite, source).unwrap();
    let fmt = || {
        let mut cmd = parcel();
        cmd.current_dir(&project).arg("fmt");
        cmd
    };
    assert!(!fmt().arg("--check").output().unwrap().status.success());
    assert_eq!(fs::read_to_string(&suite).unwrap(), source);
    assert!(fmt().status().unwrap().success());
    assert!(fmt().arg("--check").status().unwrap().success());
    assert!(
        fs::read_to_string(&suite)
            .unwrap()
            .contains("    assert(true)")
    );
}

#[test]
fn byte_push_respects_live_slices() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("borrow.parcel");
    fs::write(
        &path,
        r#"@bake(std.bytes)
@bake(std.slice)
declare main() {
    var data:List<u8> = [1]
    const view = slice.view(ref data, 0, 1)
    bytes.push_u16_be(ref mut data, 42)
    const first = view.get(0)
}"#,
    )
    .unwrap();
    let output = parcel().arg("check").arg(path).output().unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success() && error.contains("conflicting access to borrowed binding 'data'"),
        "{error}"
    );
}
