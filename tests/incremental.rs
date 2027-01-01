use std::{fs, process::Command};

#[test]
fn incremental_builds_track_imports_profiles_and_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let invoke = |cwd: &std::path::Path, args: &[&str], ok: bool| {
        let out = Command::new(env!("CARGO_BIN_EXE_parcel"))
            .current_dir(cwd)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.success(), ok, "{args:?}: {out:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    invoke(root, &["new", "demo"], true);
    let app = root.join("demo");
    let exe = app
        .join("target/dev/demo")
        .with_extension(std::env::consts::EXE_EXTENSION);
    let build = |args: &[&str], ok| invoke(&app, args, ok);
    fs::write(
        app.join("src/main.parcel"),
        "@bake(std.io)\n@bake(math)\ndeclare main() { io.println(math.answer()) }",
    )
    .unwrap();
    let dep = app.join("src/math.parcel");
    let change =
        |v: &str| fs::write(&dep, format!("declare pub answer():int {{ return {v} }}")).unwrap();
    let args = &["build", "-v"];
    change("35");
    assert!(build(args, true).contains("compiled"));
    let run = || Command::new(&exe).output().unwrap().stdout;
    assert_eq!(run(), b"35\n");
    assert!(build(args, true).contains("fresh"));
    change("36");
    let stats = build(args, true);
    assert!(
        stats.contains("reused ") && !stats.contains("reused 0"),
        "{stats}"
    );
    assert_eq!(run(), b"36\n");
    let bytes = fs::read(&exe).unwrap();
    assert!(bytes.windows(11).any(|s| s == b"math.parcel"));
    change("missing");
    build(args, false);
    change("36");
    // Force a rebuild with both a damaged executable and truncated cache entries.
    for entry in fs::read_dir(app.join("target/dev/.parcel-cache")).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            for blob in fs::read_dir(path).unwrap() {
                fs::write(blob.unwrap().path(), b"truncated").unwrap();
            }
        }
    }
    fs::write(&exe, b"broken").unwrap();
    assert!(build(args, true).contains("compiled"));
    assert_eq!(run(), b"36\n");
    build(&["build", "--no-incremental"], true);
    assert_eq!(run(), b"36\n");
    build(&["build", "--release"], true);
    let release = app.join("target/release").join(exe.file_name().unwrap());
    assert!(
        !fs::read(&release)
            .unwrap()
            .windows(11)
            .any(|s| s == b"math.parcel")
    );
    build(&["build", "--release", "-g"], true);
    assert!(
        fs::read(&release)
            .unwrap()
            .windows(11)
            .any(|s| s == b"math.parcel")
    );
    build(&["clean"], true);
    for profile in ["dev", "release"] {
        assert!(
            !app.join("target")
                .join(profile)
                .join(".parcel-cache")
                .exists()
        );
    }
}
