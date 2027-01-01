use std::{fs, process::Command};

#[test]
fn json_values_move_into_containers() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("move.parcel");
    fs::write(
        &source,
        r#"@bake(std.json)
declare main() {
    var root = json.array()
    const value = json.null()
    root.push(value)
    root.push(value)
}"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_parcel"))
        .arg("check")
        .arg(source)
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success() && error.contains("use of moved binding"),
        "{error}"
    );
}
