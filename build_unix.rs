//! Build a position-independent runtime with separate code and data slots.
//! The standalone compiler needs no assembler, headers or linker at runtime.
use std::{env, fmt::Write, fs, path::PathBuf, process::Command};

pub fn build() {
    println!("cargo:rerun-if-changed=build_unix.rs");
    println!("cargo:rerun-if-changed=bootstrap/linker/unix_runtime.c");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let apple = env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos";
    let prefix = if apple { "_" } else { "" };
    let branch = if env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "aarch64" {
        "b"
    } else {
        "jmp"
    };
    let mut asm = String::from(".text\n");
    for name in super::CRT_SYMBOLS {
        writeln!(
            asm,
            ".globl {prefix}parcel_crt_{name}\n{prefix}parcel_crt_{name}:\n {branch} {prefix}{name}"
        )
        .unwrap();
    }
    writeln!(
        asm,
        ".p2align 12\n.globl {prefix}parcel_code\n{prefix}parcel_code:\n.space 16777216,0"
    )
    .unwrap();
    if !apple {
        asm.push_str(".section .note.GNU-stack,\"\",%progbits\n");
    }
    fs::write(out.join("slots.S"), asm).unwrap();
    let mut cc = Command::new(env::var_os("CC").unwrap_or_else(|| "cc".into()));
    cc.args([
        "-O2",
        "-fPIE",
        "bootstrap/linker/unix_runtime.c",
        "std/runtime/host.c",
        "std/runtime/net.c",
    ])
    .arg(out.join("slots.S"))
    .args(["-lm", "-o"])
    .arg(out.join("parcel-runtime.exe"));
    if apple {
        cc.arg("-Wl,-adhoc_codesign");
    } else {
        cc.arg("-pie");
    }
    assert!(cc.status().unwrap().success(), "runtime build failed");
}
