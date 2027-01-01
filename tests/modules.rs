use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn invoke(action: &str, path: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_parcel"))
        .arg(action)
        .arg(path)
        .output()
        .unwrap()
}
fn run(path: &Path, expected: &str) {
    let result = invoke("run", path);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&result.stdout), expected);
}
fn reject(path: &Path, expected: &str) {
    for action in ["check", "build"] {
        let result = invoke(action, path);
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.code(), Some(1), "{stderr}");
        assert!(stderr.contains(expected), "{expected}: {stderr}");
    }
}
#[test]
fn shipped_programs() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    run(&examples.join("modules/main.parcel"), "5\n");
    run(
        &examples.join("modules/imports.parcel"),
        "5\n14\n9\nHello from Parcel\n",
    );
    run(
        &examples.join("stdlib.parcel"),
        "Hello, Parcel\n42\n7\n10\n1.41421356237309\n",
    );
}
#[test]
fn folders_file_names_diamonds_and_private_helpers() {
    let d = tempfile::tempdir().unwrap();
    let main = d.path().join("main.parcel");
    let lib = d.path().join("lib");
    fs::create_dir(&lib).unwrap();
    fs::write(
        d.path().join("base.parcel"),
        "declare pub twice(x:int):int{return 2*x}",
    )
    .unwrap();
    for (file, n) in [("left", 2), ("right", 3)] {
        fs::write(
            lib.join(format!("{file}.parcel")),
            format!(
                r#"@bake("../base.parcel")
declare helper():int{{return {n}}}
declare pub value():int{{return base.twice(helper())}}"#
            ),
        )
        .unwrap();
    }
    fs::write(lib.join("notes.txt"), "not a module").unwrap();
    fs::write(&main,"@bake(lib)\n@bake(std.io as out)\ndeclare main(){out.println(lib.left.value()+lib.right.value())}").unwrap();
    run(&main, "10\n");
    fs::write(&main, "@bake(lib)\ndeclare main(){lib.value()}").unwrap();
    reject(&main, "ambiguous export");
    fs::write(&main, "@bake(lib)\ndeclare main(){lib.left.helper()}").unwrap();
    reject(&main, "private declaration");
    assert!(invoke("check", &lib.join("left.parcel")).status.success());
    assert!(!invoke("build", &lib.join("left.parcel")).status.success());
}
#[test]
fn imported_types_traits_and_generics() {
    let d = tempfile::tempdir().unwrap();
    let main = d.path().join("main.parcel");
    fs::write(
        d.path().join("models.parcel"),
        r#"@bake(std.io)
declare pub trait Read { declare read(self:ref Self):int }
declare pub type Entry { n:int }
declare pub enum Choice<T>{ Value(x:T); Empty }
declare pub class Counter:Read {
    pub n:int
    declare pub read(self:ref Self):int{return self.n}
    declare drop(self:ref mut Self){io.println("dropped")}
}
declare pub get<T:Read>(x:ref T):int{return x.read()}
declare pub id<T>(x:T):T{return x}"#,
    )
    .unwrap();
    fs::write(
        &main,
        r#"@bake(models as m)
@bake(models.{Entry as Item, get})
@bake(std.io.{println})
declare type Other:m.Read {
    declare pub read(self:ref Self):int{return self.n}
    n:int
}
declare main(){
    const c=m.Counter {n:12}
    println(get(ref c))
    const other=Other {n:9}
    println(m.get(ref other))
    const e:Item=m.Entry {n:7}
    const x:m.Choice<Item> = m.Choice<m.Entry>.Value(m.id<Item>(e))
    match x {case m.Choice.Value(v){println(v.n)}; case m.Choice.Empty{}}
}"#,
    )
    .unwrap();
    run(&main, "12\n9\n7\ndropped\n");
}
#[test]
fn module_errors_have_file_scope_and_locations() {
    let d = tempfile::tempdir().unwrap();
    let main = d.path().join("main.parcel");
    let dep = d.path().join("dep.parcel");
    fs::write(&dep, "declare pub foo(){}\ndeclare secret(){}").unwrap();
    for (src, message) in [
        (
            "@bake(dep)\ndeclare main(){dep.secret()}",
            "private declaration",
        ),
        (
            "@bake(dep.{secret})\ndeclare main(){}",
            "private declaration",
        ),
        (
            "@bake(dep)\ndeclare main(){dep.missing()}",
            "does not export",
        ),
        (
            "@bake(dep)\n@bake(dep)\ndeclare main(){}",
            "duplicate import",
        ),
        (
            "@bake(dep.{foo})\ndeclare foo(){}\ndeclare main(){}",
            "duplicate import",
        ),
        ("@bake(missing)\ndeclare main(){}", "cannot import"),
        ("@bake(dep)\ndeclare main(){foo()}", "unknown function"),
        (
            "@bake(std.not_here)\ndeclare main(){}",
            "unknown standard module",
        ),
    ] {
        fs::write(&main, src).unwrap();
        reject(&main, message);
    }
    fs::write(
        &main,
        "@bake(dep)\n@bake(std.io)\ndeclare main(){dep.foo()}",
    )
    .unwrap();
    fs::write(&dep, "@bake(main)\ndeclare pub foo(){}").unwrap();
    reject(&main, "import cycle");
    fs::write(&dep, "declare pub foo(){io.println(2)}").unwrap();
    reject(&main, "requires @bake");
    fs::write(
        &dep,
        "declare pub foo(){\nconst s=\"a\";const t=s\nconst u=s\n}",
    )
    .unwrap();
    reject(&main, "dep.parcel:3:");
    fs::write(&dep, "declare pub foo(){\nconst =\n}").unwrap();
    reject(&main, "dep.parcel:2:");
}
#[test]
fn standard_library_can_borrow_strings_and_check_values() {
    let d = tempfile::tempdir().unwrap();
    let main = d.path().join("main.parcel");
    fs::write(
        &main,
        r#"@bake(std.io)
@bake(std.string as s)
@bake(math.{abs, max, min, sqrt})
@bake(std.test)
declare main(){
    const name="界"
    const text=s.concat(ref name,ref name)
    io.println(s.len(ref text))
    io.println(name)
    const copy=s.copy(ref text)
    test.assert(s.equals(ref text,ref copy))
    test.assert_ne(min(1,3),max(1,3))
    io.println(abs(-4))
    io.println(sqrt(0.25))
}"#,
    )
    .unwrap();
    run(&main, "6\n界\n4\n0.5\n");
}
#[test]
fn build_protects_imported_sources() {
    let d = tempfile::tempdir().unwrap();
    let main = d.path().join("main.parcel");
    let dep = d.path().join("dep.parcel");
    let text = "declare pub foo(){}";
    fs::write(&dep, text).unwrap();
    fs::write(&main, "@bake(dep.parcel)\ndeclare main(){dep.foo()}").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_parcel"))
        .arg("build")
        .arg(main)
        .arg("-o")
        .arg(&dep)
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&output.stderr).contains("overwrite source"));
    assert_eq!(fs::read_to_string(dep).unwrap(), text);
}

#[test]
fn folder_and_file_conflicts_are_explicit() {
    let d = tempfile::tempdir().unwrap();
    let main = d.path().join("main.parcel");
    fs::create_dir(d.path().join("items")).unwrap();
    fs::write(
        d.path().join("items.parcel"),
        "declare pub n():int{return 1}",
    )
    .unwrap();
    fs::write(&main, "@bake(items)\ndeclare main(){}").unwrap();
    reject(&main, "ambiguous module");
    fs::write(&main, "@bake(\"items/\")\ndeclare main(){}").unwrap();
    reject(&main, "no Parcel files");
    fs::write(
        d.path().join("items/values.parcel"),
        "declare pub n():int{return 2}",
    )
    .unwrap();
    fs::write(&main,"@bake(\"items.parcel\" as single)\n@bake(\"items/\" as group)\n@bake(std.io)\ndeclare main(){io.println(single.n()+group.n())}").unwrap();
    run(&main, "3\n");
}

#[test]
fn compile_time_contracts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.parcel");
    let write = |body: &str| {
        fs::write(
            &path,
            format!("@bake(std.compile as c)\ndeclare main() {{ {body} }}"),
        )
        .unwrap()
    };
    write(
        r#"proof { 2 + 3 * 4 == 14; !false; true || 1 / 0 == 1 } incorrect { c.prevent() }; c.assert(-2 < 0 && true, "unexpected")"#,
    );
    run(&path, "");
    for (body, error) in [
        ("proof { false } incorrect { c.prevent() }", "proof failed"),
        ("c.prevent()", "only statement"),
        (
            "proof { false } incorrect { return; c.prevent() }",
            "only statement",
        ),
        ("proof { true } incorrect { c.prevent(1) }", "no arguments"),
        (r#"c.assert(false, "missing feature")"#, "missing feature"),
        (r#"c.assert(1 / 0 == 0, "bad")"#, "division by zero"),
        (
            r#"c.assert(9223372036854775807 + 1 == 0, "bad")"#,
            "overflow",
        ),
        (r#"c.assert(1, "bad")"#, "boolean"),
        ("c.assert(true)", "string literal"),
    ] {
        write(body);
        reject(&path, error);
        assert!(
            !path
                .with_extension(std::env::consts::EXE_EXTENSION)
                .exists()
        );
    }
    fs::write(&path, "@bake(std.compile.{prevent as stop})\ndeclare f(x:int){proof { x>0 } incorrect {stop()}}\ndeclare main(){var x = 1; f(x)}").unwrap();
    run(&path, "");
}

#[test]
fn static_proofs_check_each_call() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.parcel");
    let source = r#"@bake(std.io)
@bake(std.compile)
declare testProofChecker(a:int):int {
    proof { a != 0 } incorrect { compile.prevent() }
    return a
}
declare main() {
    io.println(testProofChecker(5))
    io.println(testProofChecker(0))
}"#;
    fs::write(&path, source).unwrap();
    for action in ["check", "build", "run"] {
        let output = invoke(action, &path);
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success());
        assert!(
            error.contains("proof failed") && error.contains("main.parcel:9:"),
            "{error}"
        );
        assert!(output.stdout.is_empty());
    }
    fs::write(&path, source.replace("Checker(0)", "Checker(1 - 2)")).unwrap();
    run(&path, "5\n-1\n");

    fs::write(
        dir.path().join("guard.parcel"),
        r#"@bake(std.compile.{prevent as stop})
declare pub guard(flag:boolean, x:int, ignored:int) {
    proof { flag; x != 0; 10 / x > 0 } incorrect { stop() }
}"#,
    )
    .unwrap();
    let call = |args: &str| {
        fs::write(
            &path,
            format!("@bake(guard)\ndeclare main() {{ var n = 1; guard.guard({args}, n) }}"),
        )
        .unwrap()
    };
    call("true, 2");
    run(&path, "");
    call("false, 2");
    reject(&path, "proof failed");
    call("true, 0");
    reject(&path, "proof failed");
    call("true, n");
    run(&path, "");
}

#[test]
fn hybrid_contracts_evaluate_arguments_once_and_guard_returns() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.parcel");
    let source = r#"@bake(std.compile)
@bake(std.io)
declare next(n:ref mut int):int {
    n += 1
    return n
}
declare checked(n:int):int {
    proof { n != 0; 12 / n > 0; result == n } incorrect { compile.prevent() }
    if n == 2 { return 3 }
    return n
}
declare main() {
    var count = 4
    io.println(checked(5))
    io.println(checked(next(ref mut count)))
    io.println(count)
}"#;
    fs::write(&path, source).unwrap();
    run(&path, "5\n5\n5\n");
    for start in ["-1", "1"] {
        fs::write(
            &path,
            source.replace("count = 4", &format!("count = {start}")),
        )
        .unwrap();
        assert!(invoke("check", &path).status.success());
        let out = invoke("run", &path);
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success());
        assert!(
            error.contains("compile.prevent: proof failed for 'checked'"),
            "{error}"
        );
    }
}

#[test]
fn hybrid_conditions_keep_short_circuit_and_type_checks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.parcel");
    let write = |proof: &str, args: &str| {
        fs::write(&path, format!("@bake(std.compile)\ndeclare f(flag:boolean, n:int) {{ proof {{ {proof} }} incorrect {{ compile.prevent() }} }}\ndeclare main() {{ var b = true; f({args}) }}")).unwrap();
    };
    write("flag || 1 / n > 0", "b, 0");
    run(&path, "");
    write("flag; n != 0", "b, 0");
    reject(&path, "proof failed");
    write("n + 1", "b, 1");
    reject(&path, "boolean");
    write("flag || f(true, 1)", "b, 1");
    reject(&path, "side-effect-free");
    fs::write(
        &path,
        "@bake(std.compile)\ndeclare main() { var b = true; compile.assert(b, \"strict\") }",
    )
    .unwrap();
    reject(&path, "constant boolean");
}

#[test]
fn hybrid_proofs_distinguish_known_and_dynamic_bindings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.parcel");
    let source = r#"@bake(std.compile)
declare guard(x:int, y:number) {
    proof { x != 0; y > 0.0 } incorrect { compile.prevent() }
}
declare main() {
    const one = 1
    const zero = one - 1
    guard(zero, 1.0)
}"#;
    fs::write(&path, source).unwrap();
    reject(&path, "proof failed");
    fs::write(&path, source.replace("guard(zero, 1.0)", "guard(one, 1.0)")).unwrap();
    run(&path, "");
    for changed in [
        source.replace("const zero", "var zero"),
        source.replace("guard(zero, 1.0)", "guard(one, 0.0)"),
    ] {
        fs::write(&path, changed).unwrap();
        assert!(invoke("check", &path).status.success());
        let output = invoke("run", &path);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("proof failed for 'guard'"));
    }
}
