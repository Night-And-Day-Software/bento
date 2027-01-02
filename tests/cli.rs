use std::{
    fs,
    process::{Command, Output},
};

fn parcel() -> Command {
    Command::new(env!("CARGO_BIN_EXE_parcel"))
}

fn invoke(action: &str, source: &str) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.parcel");
    fs::write(&path, source).unwrap();
    parcel().arg(action).arg(path).output().unwrap()
}

#[test]
fn linked_mvp_runs_without_source() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("input.parcel");
    fs::write(&source, include_str!("../examples/mvp.parcel")).unwrap();
    let exe = dir.path().join("output");
    assert!(
        parcel()
            .arg("build")
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    fs::remove_file(source).unwrap();
    #[cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]
    {
        use object::{Object, ObjectSymbol};
        let bytes = fs::read(&exe).unwrap();
        let file = object::File::parse(&bytes[..]).unwrap();
        assert!(file.symbol_by_name("_start").is_some());
        assert!(file.dynamic_symbols().all(|s| !s.is_undefined()));
        assert!(file.imports().unwrap().is_empty());
    }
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
            !output.status.success() && stderr.contains(message) && stderr.contains("test.parcel"),
            "{source}: {stderr}"
        );
    }
}

#[test]
fn check_does_not_need_a_linker() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("empty.parcel");
    fs::write(&src, "declare main() {\n}\n").unwrap();
    assert!(
        parcel()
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
    let result = invoke("run", include_str!("../examples/ownership.parcel"));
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
    var text = "Parcel 🍱 100%"
    const copy = text.clone()
    text = ""
    io.println(text)
    io.println(copy)
}"#,
    );
    assert!(result.status.success(), "{result:?}");
    assert_eq!(
        result.stdout,
        "0\n9223372036854775807\ntrue\nfalse\n\nParcel 🍱 100%\n".as_bytes()
    );
}

fn runs(source: &str, expected: &str) {
    let result = invoke("run", source);
    assert!(
        result.status.success(),
        "{source}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, expected.as_bytes());
}

#[test]
fn typed_arithmetic_and_precedence() {
    runs(
        r#"@bake(std.io)
declare scale(a:f32,b:f32):f32 { return a*b }
declare main(){
    var n:i16 = -15
    n -= 5
    n *= 3
    n /= 4
    n %= 4
    io.println(n)
    const a:i8 = -128
    io.println(a >> 2)
    const b:u8 = 255
    io.println(~b)
    io.println(b << 1)
    io.println(1 | 2 ^ 3 & 4)
    io.println(1 + 2 * 3 << 1)
    const end:u8 = 255
    for i in 254..=end {io.println(i)}
    const x:i64 = -4
    const y:number = x as f64 + 1.5
    io.println(y)
    io.println(scale(2.5,4))
    io.println(4.25 % 2.0)
    io.println(2.9 as int)
    io.println('界')
    io.println('A' as u32 + 1 as u32)
    io.println(128640 as char)
    io.println('a' < 'z' && !false)
}"#,
        "-3\n-32\n0\n254\n3\n14\n254\n255\n-2.5\n10\n0.25\n2\n界\n66\n🚀\ntrue\n",
    );
}

#[test]
fn integer_widths_and_calls() {
    let mut source = String::from("@bake(std.io)\n");
    let mut body = String::from("declare main(){\n");
    let mut expected = String::new();
    for t in [
        "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize",
    ] {
        source.push_str(&format!(
            "declare inc{t}(v:ref mut {t}):{t} {{ v+=1; return v * 2 }}\n"
        ));
        body.push_str(&format!(
            "var x{t}:{t}=4; io.println(inc{t}(ref mut x{t})); io.println(x{t} > 3)\n"
        ));
        expected.push_str("10\ntrue\n");
    }
    runs(&(source + &body + "}"), &expected);
    runs(
        r#"@bake(std.io)
declare main(){
    const a:u128=340282366920938463463374607431768211455
    const b:i128=-170141183460469231731687303715884105728
    io.println(a)
    io.println(b)
    io.println((a >> 64) as u64)
    io.println(a % 2)
    io.println(b / 2)
    io.println((42.0 as i128) as f32)
}"#,
        "340282366920938463463374607431768211455\n-170141183460469231731687303715884105728\n18446744073709551615\n1\n-85070591730234615865843651857942052864\n42\n",
    );
}

#[test]
fn short_circuit_preserves_evaluation_order() {
    runs(
        r#"@bake(std.io)
declare touch(n:ref mut int):boolean { n+=1; return true }
declare show(a:string,b:boolean) {io.println(a); io.println(b)}
declare main(){
    var n=0
    show("first", false && touch(ref mut n) || true)
    io.println(true || 1/0 == 0)
    io.println(true && (false || touch(ref mut n)))
    io.println(n)
}"#,
        "first\ntrue\ntrue\ntrue\n1\n",
    );
}

#[test]
fn invalid_scalars_and_operators() {
    for (body, message) in [
        ("const x:u8 = 256", "out-of-range"),
        ("const x:i8 = -129", "out-of-range"),
        ("const x:u16 = -1", "out-of-range"),
        ("const x:i32=1; const y:u32=2; const z=x+y", "expected i32"),
        ("const x=1.5 & 1.0", "invalid"),
        ("const x=3 && 2", "invalid"),
        ("const x=true as int", "invalid conversion"),
        ("const x='a'+ 'b'", "invalid"),
        ("const x:char = 65", "expected char"),
        ("const a=true; const b=false && move a; const c=a", "moved"),
    ] {
        let result = invoke("check", &format!("declare main(){{{body}}}"));
        let err = String::from_utf8_lossy(&result.stderr);
        assert!(
            !result.status.success() && err.contains(message),
            "{body}: {err}"
        );
    }
}

#[test]
fn checked_operations_trap_in_native_code() {
    for body in [
        "var a:i8=127; a+=1",
        "var a:u16=0; a-=1",
        "var a:i64=-9223372036854775808; a/= -1",
        "var a:u128=340282366920938463463374607431768211455; a*=2",
        "const x=256 as u8",
        "const x:u64=18446744073709551615; const y=x as i8",
        "const x=55296 as char",
        "const x=1 << 64",
        "const x=1%0",
        "const x=1e100 as f32",
        "const x=1e100 as u128",
        "const x=-0.25 as u128",
        "const x=0.0 / 0.0; const y=x as i128",
        "const a:i128=-170141183460469231731687303715884105728; const b=a % -1",
        "const a:i128=-170141183460469231731687303715884105728; const b=a / -1",
        "const a:u128=10; const b=a / 0",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("trap.parcel");
        let exe = dir.path().join("trap");
        fs::write(&path, format!("declare main(){{{body}}}")).unwrap();
        let result = parcel()
            .arg("build")
            .arg(path)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{body}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(
            !Command::new(exe)
                .current_dir(dir.path())
                .status()
                .unwrap()
                .success(),
            "{body}"
        );
    }
}

#[test]
fn explicit_void_and_never() {
    runs(
        "declare spin():never { loop {} }\ndeclare f():void {return}\ndeclare main():void { f() }",
        "",
    );
    for body in ["return", "var x=1"] {
        let result = invoke(
            "check",
            &format!("declare f():never {{ {body} }}\ndeclare main() {{}}"),
        );
        assert!(
            !result.status.success()
                && String::from_utf8_lossy(&result.stderr).contains("never function")
        );
    }
}

#[test]
fn explicit_wrapping_arithmetic() {
    runs(
        r#"@bake(std.io)
declare main(){
    const a:u8=255
    io.println(a.wrapping_add(1))
    const b:i16=-32768
    io.println(b.wrapping_sub(1))
    const c:u128=340282366920938463463374607431768211455
    io.println(c.wrapping_mul(2))
    io.println(1+2.5)
}"#,
        "0\n32767\n340282366920938463463374607431768211454\n3.5\n",
    );
}

#[test]
fn checked_contracts() {
    runs(include_str!("../examples/contracts.parcel"), "4.5\n0\n30\n");
    runs(
        r#"@bake(std.io)
declare count(n:ref mut int):int { n+=1; return n }
declare bounded(a:int,n:ref mut int):int {
    proof { a!=0; 10/a>0; result>=2; result<4 }
    incorrect {return -1}
    if a==1 {return count(ref mut n)}
    loop {return count(ref mut n)}
}
declare main(){
    var n=0
    for a in 0..5 {io.println(bounded(a,ref mut n))}
    io.println(n)
}"#,
        "-1\n-1\n2\n3\n-1\n4\n",
    );
}

#[test]
fn contracts_preserve_owners_and_borrowed_results() {
    runs(
        r#"@bake(std.io)
declare class Box {
    pub x:int
    declare drop(self:ref mut Self){io.println(self.x)}
    declare pub get(self:ref Self):int {
        proof { result == self.x } incorrect {return 0}
        return self.x
    }
}
declare build(x:int):Box{
    proof {result.x>0} incorrect {return Box{x:2}}
    return Box{x:x}
}
declare borrow(x:ref int):ref int {
    proof {result==x} incorrect {panic("bad reference")}
    return x
}
declare text(x:string):string {
    proof {result!="bad"} incorrect {return "fallback"}
    return x
}
declare main(){
    const b=build(-1)
    io.println(b.get())
    io.println(borrow(ref b.x))
    io.println(text("bad"))
}"#,
        "-1\n2\n2\nfallback\n2\n",
    );
}

#[test]
fn contract_diagnostics() {
    for (body, message) in [
        (
            "proof { x } incorrect {return 0}; return x",
            "expected boolean",
        ),
        (
            "proof { true } incorrect {if x>0 {return x}}; return x",
            "must terminate",
        ),
        (
            "proof { true } incorrect {panic(1)}; return x",
            "expected string",
        ),
        (
            "proof { result>0 || side() } incorrect {return 0}; return x",
            "side-effect-free",
        ),
        (
            "proof { move x>0 } incorrect {return 0}; return x",
            "side-effect-free",
        ),
        (
            "proof { y>0 } incorrect {return 0}; const y=1; return y",
            "unknown binding",
        ),
        (
            "const y=0; proof {true} incorrect {return y}; return x",
            "start of a function",
        ),
        (
            "proof { true } incorrect {return false}; return x",
            "expected int",
        ),
        ("proof {true}; return x", "unexpected"),
    ] {
        let src = format!(
            "declare side():boolean {{return true}}\ndeclare f(x:int):int {{{body}}}\ndeclare main(){{}}"
        );
        let result = invoke("check", &src);
        let err = String::from_utf8_lossy(&result.stderr);
        assert!(
            !result.status.success() && err.contains(message),
            "{src}: {err}"
        );
    }
    let void = invoke(
        "check",
        "declare main(){proof {result>0} incorrect {return}}",
    );
    assert!(String::from_utf8_lossy(&void.stderr).contains("result requires"));
}

#[test]
fn contract_panic_stops_the_native_program() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("fail.parcel");
    fs::write(
        &src,
        r#"declare bad():int{
        proof {result == 0} incorrect {panic("wrong result")}
        return 1
    }
    declare main(){bad()}"#,
    )
    .unwrap();
    let output = parcel()
        .current_dir(dir.path())
        .arg("run")
        .arg(src)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("wrong result"),
        "{output:?}"
    );
}

#[test]
fn interpolation_and_fmt() {
    runs(
        include_str!("../examples/format.parcel"),
        "Hello, Parcel! {total} = 24.50\nParcel costs 3.50 per item\nHex 07, binary 111, ready true\n7\n",
    );
    let out = invoke("test", include_str!("../examples/format_tests.parcel"));
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("4 passed, 0 failed"));
    runs(
        r#"@bake(std.io)
@bake(std.fmt.{format as show})
declare main() {
    const x = "ok"
    io.println(show("{{{}}} {x} {:03}", x, 5))
    io.println(string.new("{x}"))
    io.println("nested: {show("{}", 8)}")
}"#,
        "{ok} ok 005\nok\nnested: 8\n",
    );
}

#[test]
fn invalid_interpolation_and_formats() {
    for (expr, error) in [
        (r#""{missing}""#, "unknown binding"),
        (r#""{x""#, "unclosed interpolation"),
        (r#""x}""#, "unmatched"),
        (r#""{}""#, "empty interpolation"),
        (r#""{true:.2}""#, "invalid for boolean"),
        (r#""{42:wat}""#, "invalid format specifier"),
        (r#""{42:99999}""#, "invalid format specifier"),
        (r#"fmt.format("{}", 1, 2)"#, "unused format argument"),
        (r#"fmt.format("{}")"#, "missing argument"),
        (r#"fmt.format(x, 1)"#, "expects a string literal"),
        (r#""\q""#, "invalid string escape"),
        (r#""{move x} {x}""#, "use of moved binding"),
    ] {
        let source = format!("@bake(std.fmt)\ndeclare main() {{ const x=\"ok\"; const s={expr} }}");
        let out = invoke("check", &source);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && stderr.contains(error),
            "{expr}: {stderr}"
        );
    }
}

#[test]
fn c_abi_and_unsafe_scope() {
    let run = invoke(
        "run",
        r#"@bake(std.io)
declare extern "C" puts(s:ptr<const u8>):i32
declare extern "C" fflush(stream:usize):i32
extern "C" {
    declare strlen(s: cstr) -> usize
    declare abs(n: i32) -> i32
    declare cos(n: f64) -> f64
    declare tolower(n: i32) -> i32
}
pub declare length() -> usize { unsafe { return strlen(c"é") } }
declare main() {
    unsafe {
        puts(c"hello {C}")
        fflush(0) -- Flush buffered C output before direct Parcel writes.
        io.println(abs(-42))
        io.println(tolower(-1))
        io.println(cos(0.0))
    }
    io.println(length())
}"#,
    );
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"hello {C}\n42\n-1\n1\n2\n");
    for (source, error) in [
        (
            r#"declare extern "C" puts(s:cstr):i32
declare main(){ unsafe { puts(c"ok") }; puts(c"bad") }"#,
            "unsafe block",
        ),
        (
            r#"declare extern "C" puts(s:cstr):i32
declare main(){ const n = puts(c"bad") }"#,
            "unsafe block",
        ),
        (
            r#"declare extern "C" puts(s:cstr):i32
declare main(){ unsafe { puts("owned") } }"#,
            "expected cstr",
        ),
        (
            r#"declare extern "C" bad(s:string)
declare main(){}"#,
            "unsupported C ABI",
        ),
        (
            r#"declare extern "C" bad<T>(s:T)
declare main(){}"#,
            "cannot be generic",
        ),
    ] {
        let result = invoke("check", source);
        assert!(
            !result.status.success() && String::from_utf8_lossy(&result.stderr).contains(error),
            "{source} {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[test]
fn link_external_archive_from_imported_module() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("sample.c"),
        r#"#include <stdint.h>
typedef struct { int8_t x; double y; uint16_t z; } Sample;
Sample update(Sample a) { a.x--; a.y *= 2; a.z++; return a; }
uint32_t bump(uint32_t x) {return x + 1;}
int8_t narrow(int8_t x, uint16_t y) {return x + (y == 65535);}
uint16_t invoke_callback(uintptr_t cb) {
    return ((uint16_t (*)(int8_t, uint16_t))cb)(-3, 65535);
}
"#,
    )
    .unwrap();
    for (tool, args) in [
        ("cc", &["-c", "sample.c"][..]),
        ("ar", &["rcs", "libsample.a", "sample.o"][..]),
    ] {
        assert!(
            Command::new(tool)
                .current_dir(root)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    fs::write(
        root.join("native.parcel"),
        r#"extern "C" {
        pub declare update(a:Sample):Sample
        pub declare bump(x: u32) -> u32
        pub declare narrow(x:i8, y:u16):i8
        pub declare invoke_callback(cb:usize):u16
    }
    pub declare type Sample { x:i8; y:f64; z:u16 }"#,
    )
    .unwrap();
    fs::write(
        root.join("main.parcel"),
        r#"@bake(std.io)
@bake(native)
declare adjust(x:i8, y:u16):u16 { return ((x as int) + (y as int)) as u16 }
declare main() {
    unsafe {
        const sample = native.update(native.Sample { x:-7; y:1.25; z:65534 })
        io.println(sample.x)
        io.println(sample.y)
        io.println(sample.z)
        io.println(native.bump(4294967294))
        io.println(native.narrow(-8, 65535))
        io.println(native.invoke_callback(c_callback(adjust)))
    }
}"#,
    )
    .unwrap();
    let output = parcel()
        .current_dir(root)
        .args(["run", "--release", "main.parcel", "-L", ".", "-l", "sample"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"-8\n2.5\n65535\n4294967295\n-7\n65532\n");
}

#[test]
fn raw_pointer_access_is_typed_and_lexically_unsafe() {
    runs(include_str!("../examples/pointers.parcel"), "42\n");
    for (body, expected) in [
        ("const x = *p", "unsafe block"),
        ("*p = 0", "unsafe block"),
        ("const x = ptr_offset(p, 1)", "unsafe block"),
        ("const x = p as usize", "unsafe block"),
        ("unsafe { *p = 0 }", "const pointer"),
        ("unsafe { const x = *123 }", "raw pointer"),
        ("unsafe { const x = ptr_offset(p, -1) }", "out-of-range"),
        (
            "unsafe { const q = p as ptr<mut u8>; *q = true }",
            "expected u8",
        ),
        (
            "unsafe { const q = p as ptr<mut u8> }; const x = *p",
            "unsafe block",
        ),
        ("unsafe { const q = p as string }", "invalid conversion"),
    ] {
        let source = format!(r#"declare main() {{ const p = c"abc"; {body} }}"#);
        let result = invoke("check", &source);
        let err = String::from_utf8_lossy(&result.stderr);
        assert!(
            !result.status.success() && err.contains(expected),
            "{source} {err}"
        );
    }
}

#[test]
fn pointer_stride_and_load_width_match_the_pointee() {
    let mut source = String::from(
        r#"@bake(std.io)
extern "C" {
    declare malloc(n: usize) -> ptr<mut u8>
    declare free(p: ptr<mut u8>)
}
declare main() {
    unsafe {
        const p = malloc(32)
        if p as usize == 0 { panic("allocation failed") }
"#,
    );
    let mut output = String::new();
    for (ty, value, stride) in [
        ("i8", "-127", 1),
        ("u8", "255", 1),
        ("i16", "-32768", 2),
        ("u16", "65535", 2),
        ("i32", "-123456", 4),
        ("u32", "4294967295", 4),
        ("int", "-5", 8),
        ("usize", "9", 8),
        ("u128", "340282366920938463463374607431768211455", 16),
        ("i128", "-1", 16),
        ("f32", "1.25", 4),
        ("f64", "-2.5", 8),
    ] {
        source.push_str(&format!("const q{ty} = ptr_offset(p as ptr<mut {ty}>, 1)\n*q{ty} = {value}\nio.println(*q{ty})\nio.println(q{ty} as usize - p as usize)\n"));
        output.push_str(&format!("{value}\n{stride}\n"));
    }
    source.push_str("free(p)\n}\n}");
    runs(&source, &output);
}

#[test]
fn wide_runtime_matches_rust_at_word_and_rounding_boundaries() {
    let mut source = String::from("@bake(std.io)\ndeclare main(){\n");
    let mut expected = String::new();
    for (i, n) in [
        0,
        1,
        (1u128 << 64) - 1,
        1 << 64,
        (1 << 64) + 1,
        (1 << 93) + (1 << 40) + 1,
        (1 << 126) - 1,
        1 << 127,
        u128::MAX,
    ]
    .into_iter()
    .enumerate()
    {
        source.push_str(&format!("const v{i}:u128={n}\n"));
        for d in [1, 7, (1 << 64) + 3, 1 << 127] {
            source.push_str(&format!("io.println(v{i} / {d})\nio.println(v{i} % {d})\n"));
            expected.push_str(&format!("{}\n{}\n", n / d, n % d));
        }
        if n < u128::MAX {
            source.push_str(&format!(
                "io.println(v{i} as f64 as u128)\nio.println(v{i} as f32 as u128)\n"
            ));
            expected.push_str(&format!("{}\n{}\n", n as f64 as u128, n as f32 as u128));
        }
    }
    source.push_str("const a:i128 = -170141183460469231731687303715884105728\nio.println(a * 1)\nio.println(a / 3)\nio.println(a % 3)\nio.println(a as f64 as i128)\n}");
    let m = i128::MIN;
    expected.push_str(&format!("{m}\n{}\n{}\n{m}\n", m / 3, m % 3));
    runs(&source, &expected);
}

#[test]
fn decimal_rounding_carries_and_extreme_exponents() {
    runs(
        r#"@bake(std.io)
declare main() {
    io.println("{2.5:.0f} {3.5:.0f} {-0.0:.2f}")
    io.println("{9.999:.2e} {0.00001:.2E} {0.0000999:.4f}")
    io.println("{5e-324:.15e} {1.7976931348623157e308:.15e}")
    io.println("{0.1:.64f}")
    io.println(1.0 / 0.0)
    io.println(-1.0 / 0.0)
}"#,
        "2 4 -0.00\n1.00e+01 1.00E-05 0.0001\n4.940656458412465e-324 1.797693134862316e+308\n0.1000000000000000055511151231257827021181583404541015625000000000\ninf\n-inf\n",
    );
}

#[test]
fn nested_pointer_out_parameter() {
    runs(include_str!("../examples/ffi_out.parcel"), "42\n33\n");
}

#[test]
fn views_iterators_and_closures() {
    let out = invoke("test", include_str!("../examples/view_tests.parcel"));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("10 passed"));
    for (body, expected) in [
        (
            "const v = slice.view(ref xs, 0, 2); xs.push(3); v.len()",
            "borrowed",
        ),
        (
            "var v = slice.view_mut(ref mut xs, 0, 2); xs.get(0); v.set(0, 3)",
            "borrowed",
        ),
        (
            "var it = slice.iter(ref xs); xs.clear(); it.next()",
            "borrowed",
        ),
        (
            "const s = string.new(\"x\"); const f = ():string => s.clone(); const t = s",
            "moved",
        ),
        ("const f = (x:int):int => x; f(true)", "expected int"),
        ("const p = c_callback(bad)", "unsafe block"),
        ("unsafe { const p = c_callback(bad) }", "callback signature"),
        (
            "unsafe { const p = 0 as usize as ptr<const cstr>; *p = c\"x\" }",
            "const pointer",
        ),
    ] {
        let src = format!(
            "@bake(std.slice)\ndeclare bad(s:string) {{}}\ndeclare main() {{ var xs:List<int> = [1,2]; {body} }}"
        );
        let out = invoke("check", &src);
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && error.contains(expected),
            "{src} {error}"
        );
    }
    for body in [
        "const v = slice.view(ref xs, 0, 1); xs[1] = 3; v.len()",
        "var v = slice.view_mut(ref mut xs, 0, 1); const x = xs[1]; v.set(0, 3)",
        "const v = slice.view(ref xs, 0, 2); var it = v.iter(); xs[1] = 4; it.next()",
        "var it = slice.iter(ref xs); xs[0] = 3; it.next()",
    ] {
        let src = format!("@bake(std.slice)\ndeclare main() {{ var xs = [1,2]; {body} }}");
        let out = invoke("check", &src);
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && error.contains("borrowed"),
            "{src} {error}"
        );
    }
    for ty in ["List<int>", "[int; 2]"] {
        for body in [
            "var v = slice.view_mut(ref mut xs, 0, 1); v.set(1, 9)",
            "slice.view(ref xs, -1, 1)",
            "slice.view(ref xs, 2, 1)",
            "slice.view(ref xs, 0, 3)",
            "const v = slice.view(ref xs, 1, 2); v.get(1)",
        ] {
            let src = format!("@bake(std.slice)\ndeclare main() {{ var xs:{ty} = [1,2]; {body} }}");
            let out = invoke("run", &src);
            assert!(
                !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("bounds"),
                "{src} {out:?}"
            );
        }
    }
}

#[test]
fn variadic_promotions_and_foreign_diagnostics() {
    runs(
        r#"declare extern "C" printf(format:cstr, i:i8, f:f32):i32 variadic(1)
declare main() { unsafe { printf(c"%d %.1f\n", -42, 1.5) } }"#,
        "-42 1.5\n",
    );
    for (declaration, expected) in [
        (
            r#"declare extern "C" bad(x:int) variadic(1)"#,
            "variadic requires",
        ),
        (
            r#"declare type Data { x:string }
declare extern "C" bad(x:Data)"#,
            "unsupported C ABI type",
        ),
        (r#"declare extern "C" bad(x:ptr<mut string>)"#, "unexpected"),
    ] {
        let out = invoke("check", &format!("{declaration}\ndeclare main() {{}}"));
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && error.contains(expected), "{error}");
    }
}

#[test]
fn test_closures_stay_out_of_production() {
    let src = "declare main() {}\ndeclare test { const f = ():int => missing() }";
    assert!(invoke("run", src).status.success());
    assert!(!invoke("test", src).status.success());
}

#[test]
fn array_views_preserve_aggregate_ownership() {
    runs(
        r#"@bake(std.slice)
@bake(std.io)
declare main() {
    const matrix = [[1, 2], [3, 4]]
    const rows = slice.view(ref matrix, 1, 2)
    const row = rows.get(0)
    io.println(row[1])
}"#,
        "4\n",
    );
    let out = invoke(
        "check",
        r#"@bake(std.slice)
declare main() {
    var xs = ["a", "b"]
    const moved = move xs[1]
    var cursor = slice.iter(ref xs)
    cursor.next()
}"#,
    );
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && error.contains("moved"), "{error}");
}

#[test]
fn mutable_iteration_loans() {
    for ty in ["List<int>", "[int; 2]"] {
        for (body, expected) in [
            ("for x in slice.iter_mut(ref xs) { x += 1 }", "borrow mode"),
            (
                "for x in slice.iter_mut(ref mut xs) { xs[0] = 9 }",
                "borrowed",
            ),
            (
                "var it = slice.iter_mut(ref mut xs); for x in it { it.advance(); x += 1 }",
                "borrowed",
            ),
            (
                "var v = slice.view_mut(ref mut xs, 0, 2); for x in v.iter_mut() { v.set(0, 3) }",
                "borrowed",
            ),
            (
                "var it = slice.iter_mut(ref mut xs); for x in it { break }; xs[0] = 9; it.advance()",
                "borrowed",
            ),
        ] {
            let src = format!("@bake(std.slice)\ndeclare main() {{ var xs:{ty} = [1,2]; {body} }}");
            let out = invoke("check", &src);
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(
                !out.status.success() && error.contains(expected),
                "{src} {error}"
            );
        }
        let src = format!(
            "@bake(std.slice)\ndeclare escape(xs:ref mut {ty}):ref mut int {{
            for x in slice.iter_mut(ref mut xs) {{ return x }}
            panic(\"empty\")
        }}\ndeclare main() {{}}"
        );
        let out = invoke("check", &src);
        assert!(
            !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("borrowed"),
            "{out:?}"
        );
        for steps in ["", "it.advance(); it.advance(); it.advance();"] {
            let src = format!(
                "@bake(std.slice)\ndeclare main() {{ var xs:{ty} = [1,2]; var it = slice.iter_mut(ref mut xs); {steps} it.current() }}"
            );
            let out = invoke("run", &src);
            assert!(
                !out.status.success()
                    && String::from_utf8_lossy(&out.stderr).contains("no current element"),
                "{out:?}"
            );
        }
    }
}

#[test]
fn mutable_closure_captures() {
    let out = invoke("test", include_str!("../examples/closure_tests.parcel"));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("7 passed"));
    for (body, expected) in [
        ("const f = ():int => { n += 1; return n }; f()", "immutable"),
        ("const f = [ref mut n] ():int => n", "var closure"),
        (
            "var f = [ref n] ():int => { n += 1; return n }; f()",
            "immutable",
        ),
        (
            "const x = 0; var f = [ref mut x] ():int => x; f()",
            "immutable",
        ),
        ("var f = [ref mut n] ():int => n; n = 3; f()", "borrowed"),
        (
            "var f = [ref mut n] ():int => n; const copy = n; f()",
            "borrowed",
        ),
        (
            "var f = [ref mut n] ():int => n; var g = [ref mut n] ():int => n; f(); g()",
            "borrowed",
        ),
        (
            "var f = [ref mut n] ():int => n; var g = f; f(); g()",
            "moved",
        ),
        (
            "var f = [ref mut n, ref n] ():int => n",
            "duplicate closure capture",
        ),
        ("var f = [ref mut n] (n:int):int => n", "captured local"),
        (
            "var s = string.new(\"x\"); var f = ():string => move s; f()",
            "borrowed",
        ),
        (
            "var s = string.new(\"x\"); var f = ():string => s.clone(); const t = s; f()",
            "moved",
        ),
    ] {
        let src = format!("declare main() {{ var n = 1; {body} }}");
        let out = invoke("check", &src);
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && error.contains(expected),
            "{src} {error}"
        );
    }
}

#[test]
fn scoped_callable_annotations_preserve_loans() {
    let out = invoke(
        "run",
        r#"
        declare value():int { return 1 }
        declare main() {
            var x = 40
            const owned:fn():int = value
            const read:fn():int = [ref x] ():int => x
            if read() != 40 { panic("shared") }
            var add:fn mut(int):int = [ref mut x] (step:int):int => {
                x += step
                return x
            }
            add(owned())
            add(1)
            if x != 42 { panic("exclusive") }
        }
    "#,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = invoke(
        "check",
        r#"
        declare escape():fn():int {
            const n = 1
            const f:fn():int = [ref n] ():int => n
            return f
        }
        declare main() {}
    "#,
    );
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && error.contains("fn captures must be owned"),
        "{error}"
    );
}

#[test]
fn first_class_functions_and_nested_closures() {
    let out = invoke("test", include_str!("../examples/function_tests.parcel"));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("10 passed"));
    for (body, expected) in [
        (
            "const f:fn mut():int = value; f()",
            "cannot mutably borrow immutable binding",
        ),
        (
            "var f:fn mut():int = value; var g = ref mut f; f(); g()",
            "conflicting access to borrowed binding",
        ),
        (
            "var f:fn mut():int = [ref mut x] ():int => x; x = 3; f()",
            "borrowed",
        ),
        (
            "var f:fn():int = [ref mut x] ():int => x",
            "mutable closure",
        ),
        ("const f:fn mut():int = [ref x] ():int => x", "var closure"),
        (
            "const f:fn(int):int = [ref x] ():int => x",
            "expected fn(int):int, found fn():int",
        ),
        (
            "const f:fn():boolean = [ref x] ():int => x",
            "function signature mismatch",
        ),
        (
            "var f:fn mut():int = ():boolean => true",
            "expected fn mut():int, found fn mut():boolean",
        ),
        (
            "const text = string.new(\"a\"); var f:fn mut():string = ():string => text.clone(); var g = f; f()",
            "use of moved binding",
        ),
        (
            "const f:fn(int):int = ():int => x",
            "expected fn(int):int, found fn():int",
        ),
        (
            "const f:fn():boolean = value",
            "function signature mismatch",
        ),
        (
            "const f:fn():int = [ref x] ():int => x; x = 3; f()",
            "borrowed",
        ),
        (
            "const f:fn():int = [ref x] ():int => x; const g:fn():int = f",
            "fn captures must be owned",
        ),
        (
            "var f = ():int => x; const g:fn():int = f",
            "mutable closure",
        ),
        (
            "const f:fn():int = value; f(1)",
            "expects 0 arguments, got 1",
        ),
        (
            "const outer = ():int => { var inner = [ref mut x] ():int => x; return inner() }; outer()",
            "immutable",
        ),
        (
            "var outer = [ref mut x] ():int => { var inner = [ref mut x] ():int => x; x = 2; return inner() }; outer()",
            "borrowed",
        ),
        (
            "const text = string.new(\"a\"); const read:fn():string = ():string => text.clone(); const moved = read; read()",
            "moved",
        ),
    ] {
        let src =
            format!("declare value():int {{ return 1 }}\ndeclare main() {{ var x = 1; {body} }}");
        let out = invoke("check", &src);
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && error.contains(expected),
            "{src} {error}"
        );
    }
}

#[test]
fn diagnostic_codes_and_help() {
    for (body, code, help) in [
        ("const x:int = false", "E0301", "expected type"),
        (
            "const s = \"abc\"; const t = s; const u = s",
            "E0382",
            "keep ownership",
        ),
        (
            "var n = 1; const p = ref n; n = 2; const y = p",
            "E0502",
            "earlier reference",
        ),
    ] {
        let out = invoke("check", &format!("declare main() {{ {body} }}"));
        assert!(!out.status.success());
        let report = String::from_utf8_lossy(&out.stderr);
        assert!(report.contains(code) && report.contains(help), "{report}");
    }
}
