use std::{env, path::PathBuf, process::Command};

fn main() {
    let source = "libraries/std/io.rs";
    println!("cargo:rerun-if-changed={source}");
    println!("cargo:rerun-if-changed=libraries/std/heap.rs");
    println!("cargo:rerun-if-changed=libraries/std/format.rs");
    println!("cargo:rerun-if-changed=libraries/std/trace.rs");
    let object = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("io.o");
    // Cranelift emits code for the machine running Bento. Build the matching
    // runtime once, without pulling Rust's standard library into each program.
    let status = Command::new(env::var_os("RUSTC").unwrap())
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "--emit=obj",
            "--target",
        ])
        .arg(env::var_os("TARGET").unwrap())
        .args(["-Cpanic=abort", "-Copt-level=2", "-Crelocation-model=pic"])
        .arg(source)
        .arg("-o")
        .arg(object)
        .status()
        .expect("failed to invoke rustc for the Bento runtime");
    assert!(status.success(), "runtime compilation failed with {status}");
}
