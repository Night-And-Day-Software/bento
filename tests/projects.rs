use std::{fs, path::Path, process::Command};

fn invoke(root: &Path, args: &[&str], ok: bool) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_parcel"))
        .args(args)
        .current_dir(root)
        .env("PARCEL_REGISTRY", root.join("registry"))
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?}: {out:?}");
    String::from_utf8(if ok { out.stdout } else { out.stderr }).unwrap()
}

#[test]
fn project_lifecycle() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path();
    invoke(base, &["new", "demo"], true);
    invoke(base, &["new", "mathkit", "--lib"], true);
    let root = base.join("demo");
    let app = root.as_path();
    invoke(app, &["init"], false);
    invoke(app, &["add", "mathkit", "--path", "../mathkit"], true);
    fs::write(
        app.join("src/main.parcel"),
        "@bake(pkg.mathkit)\n@bake(std.io)\ndeclare main() { io.println(mathkit.answer()) }",
    )
    .unwrap();
    invoke(&app.join("src"), &["check"], true);
    assert_eq!(invoke(app, &["run"], true), "42\n");
    invoke(app, &["build", "--release"], true);
    for profile in ["dev", "release"] {
        assert!(
            app.join("target")
                .join(profile)
                .join("demo")
                .with_extension(std::env::consts::EXE_EXTENSION)
                .is_file()
        );
    }
    fs::create_dir(app.join("tests/unit")).unwrap();
    fs::write(
        app.join("tests/unit/lib.parcel"),
        "@bake(pkg.mathkit)\ndeclare test \"answer\" { assert(mathkit.answer()==42) }",
    )
    .unwrap();
    assert!(invoke(app, &["test"], true).contains("answer ... ok"));
    let before = fs::read(base.join("mathkit/package.parcel")).unwrap();
    assert!(
        invoke(
            &base.join("mathkit"),
            &["add", "demo", "--path", "../demo"],
            false
        )
        .contains("cycle")
    );
    assert_eq!(
        before,
        fs::read(base.join("mathkit/package.parcel")).unwrap()
    );
    invoke(app, &["remove", "mathkit"], true);
    assert!(invoke(app, &["check"], false).contains("undeclared package"));
    invoke(app, &["clean"], true);
    assert!(!app.join("target/dev/demo").exists());
}
#[test]
fn registry_pin() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("app");
    invoke(temp.path(), &["new", "app"], true);
    for v in ["1.0.0", "1.2.0", "2.0.0", "1.3.0"] {
        let dir = root.join("registry/colors").join(v);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("package.parcel"),
            format!("package \"colors\" {{\n    version = \"{v}\"\n    entry = \"lib.parcel\"\n}}"),
        )
        .unwrap();
        fs::write(
            dir.join("lib.parcel"),
            "declare pub blue():int { return 1 }",
        )
        .unwrap();
        if v == "2.0.0" {
            invoke(&root, &["add", "colors", "--version", "1"], true);
        }
    }
    invoke(&root, &["check"], true);
    assert!(
        fs::read_to_string(root.join("parcel.lock"))
            .unwrap()
            .contains("1.2.0")
    );
}

#[test]
fn chosen_entry_and_manifest_are_separate_from_modules() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path();
    invoke(base, &["new", "app", "--entry", "../outside.parcel"], false);
    invoke(base, &["new", "app", "--entry", "package.parcel"], false);
    invoke(base, &["new", "app", "--entry", "main.txt"], false);
    assert!(!base.join("app").exists());
    invoke(
        base,
        &["new", "app", "--entry", "./tool/start.parcel"],
        true,
    );
    let app = base.join("app");
    let manifest = fs::read_to_string(app.join("package.parcel")).unwrap();
    assert!(
        manifest.contains("entry = \"tool/start.parcel\""),
        "{manifest}"
    );
    assert_eq!(invoke(&app, &["run"], true), "Hello, Parcel!\n");

    // A library whose entry sits beside its manifest can be imported as a folder.
    invoke(
        base,
        &["new", "flat", "--lib", "--entry", "flat.parcel"],
        true,
    );
    fs::write(
        app.join("tool/start.parcel"),
        "@bake(\"../../flat/\")\n@bake(std.io)\ndeclare main() { io.println(flat.answer()) }",
    )
    .unwrap();
    assert_eq!(invoke(&app, &["run"], true), "42\n");
    invoke(&base.join("flat"), &["test"], true);
    invoke(&base.join("flat"), &["fmt", "--check"], true);
    fs::write(
        app.join("tool/start.parcel"),
        "@bake(\"../package.parcel\")\ndeclare main() {}",
    )
    .unwrap();
    assert!(invoke(&app, &["check"], false).contains("is a manifest"));

    // Editing dependencies keeps the author's comments.
    fs::write(app.join("tool/start.parcel"), "declare main() {}").unwrap();
    let manifest = format!("-- My application\n{manifest}");
    fs::write(app.join("package.parcel"), &manifest).unwrap();
    invoke(&app, &["add", "flat", "--path", "../flat"], true);
    let added = fs::read_to_string(app.join("package.parcel")).unwrap();
    assert!(added.starts_with("-- My application\n"), "{added}");
    assert!(added.contains("flat = { path = "), "{added}");
    invoke(&app, &["remove", "flat"], true);
    assert!(
        fs::read_to_string(app.join("package.parcel"))
            .unwrap()
            .starts_with("-- My application\n")
    );
}
#[test]
fn implementations() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = root.join("example.parcel");
    fs::write(
        &path,
        r#"@bake(std.io)
impl<T> Cell<T> { declare pub take(self:Self):T { return self.data } }
declare struct Cell<T> { pub data:T }
impl<T> Cell<T> { declare pub get(self:ref Self):ref T { return ref self.data } }
declare main() {
    const c = Cell { data:42 }
    io.println(c.take())
}"#,
    )
    .unwrap();
    assert_eq!(invoke(root, &["run", "example.parcel"], true), "42\n");
    let prefix = "declare trait Read { declare get(self:ref Self):int }\ndeclare struct Value { pub n:int }\ndeclare main() {}\n";
    let block = "impl Read for Value { declare get(self:ref Self):int { return self.n } }";
    for (body,message) in [
        (format!("{block}\n{block}"),"duplicate trait implementation"),
        ("impl Value { declare pub get(self:ref Self):int { return self.n } }\nimpl Read for Value {}".into(),"missing method"),
        ("impl Read for Value { declare extra(self:Self) {} }".into(),"not a member"),
        ("impl Missing {}".into(),"unknown impl target"),
        ("impl<T> Value<T> {}".into(),"record parameters"),
    ]{
        fs::write(&path,format!("{prefix}{body}")).unwrap();
        let error=invoke(root,&["check","example.parcel"],false);
        assert!(error.contains(message),"{error}");
    }
}

#[test]
fn transitive_trait_and_private_imports() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for name in ["api", "models"] {
        invoke(root, &["new", name, "--lib"], true);
    }
    invoke(root, &["new", "app"], true);
    fs::write(
        root.join("api/src/lib.parcel"),
        "declare pub trait Read { declare get(self:ref Self):int }",
    )
    .unwrap();
    invoke(
        &root.join("models"),
        &["add", "api", "--path", "../api"],
        true,
    );
    fs::write(
        root.join("models/src/lib.parcel"),
        r#"@bake(pkg.api)
pub struct Item { pub n:int }
impl api.Read for Item {
    declare get(self:ref Self):int { return self.n }
}
declare pub item():Item { return Item { n:7 } }
"#,
    )
    .unwrap();
    let app = root.join("app");
    invoke(&app, &["add", "models", "--path", "../models"], true);
    fs::write(
        app.join("src/main.parcel"),
        r#"@bake(pkg.models)
@bake(std.io)
declare main() {
    const item = models.item()
    io.println(item.get())
}"#,
    )
    .unwrap();
    assert_eq!(invoke(&app, &["run"], true), "7\n");
    fs::write(
        app.join("src/main.parcel"),
        "@bake(pkg.api)\ndeclare main() {}",
    )
    .unwrap();
    assert!(invoke(&app, &["check"], false).contains("undeclared package"));
}
