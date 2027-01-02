//! Build the runtime once when packaging the standalone compiler.
mod build_unix;

use std::{env, path::PathBuf};

pub const RUNTIME_SYMBOLS: &[&str] = &[
    "bt_heap_free",
    "bt_heap_malloc",
    "bt_heap_realloc",
    "bt_heap_strdup",
    "bt_host_access",
    "bt_host_arg",
    "bt_host_argc",
    "bt_host_bench",
    "bt_host_canonical",
    "bt_host_close",
    "bt_host_cwd",
    "bt_host_entries",
    "bt_host_entry",
    "bt_host_env",
    "bt_host_kind",
    "bt_host_link",
    "bt_host_mkdir",
    "bt_host_move",
    "bt_host_open",
    "bt_host_parent",
    "bt_host_part",
    "bt_host_pid",
    "bt_host_read",
    "bt_host_release",
    "bt_host_rmdir",
    "bt_host_run",
    "bt_host_sleep",
    "bt_host_time",
    "bt_host_unlink",
    "bt_host_windows",
    "bt_host_write",
    "bt_net_accept",
    "bt_net_accept_timeout",
    "bt_net_close",
    "bt_net_open",
    "bt_net_port",
    "bt_net_read",
    "bt_net_recv_from",
    "bt_net_resolve",
    "bt_net_send_to",
    "bt_net_timeout",
    "bt_net_write",
];

pub const CRT_SYMBOLS: &[&str] = &[
    "write", "memcpy", "memmove", "memset", "memcmp", "strlen", "strcmp", "abort", "exit", "atoi",
    "malloc", "free", "realloc", "puts", "fmod", "fmodf",
];

fn main() {
    println!("cargo:rustc-check-cfg=cfg(parcel_standalone)");
    println!("cargo:rerun-if-env-changed=PARCEL_STANDALONE");
    if env::var("PARCEL_STANDALONE").as_deref() != Ok("1") {
        return;
    }
    println!("cargo:rustc-cfg=parcel_standalone");
    println!("cargo:rerun-if-changed=std/runtime");
    match env::var("CARGO_CFG_TARGET_OS").unwrap().as_str() {
        "windows" => build_windows(),
        "linux" | "macos" => build_unix::build(),
        other => panic!("standalone packaging is unsupported on {other}"),
    }
}

fn build_windows() {
    let target = env::var("TARGET").unwrap();
    assert_eq!(
        target, "x86_64-pc-windows-msvc",
        "expected Windows x64 MSVC"
    );
    println!("cargo:rerun-if-changed=bootstrap/linker/windows_runtime.c");
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let mut cl = cc::windows_registry::find(&target, "cl.exe")
        .expect("building the Windows runtime requires Visual Studio C++ Build Tools");
    cl.current_dir(env::var_os("OUT_DIR").unwrap())
        .args([
            "/nologo",
            "/std:c11",
            "/MT",
            "/O2",
            "/D_CRT_SECURE_NO_WARNINGS",
        ])
        .arg(root.join("bootstrap/linker/windows_runtime.c"))
        .arg(root.join("std/runtime/host.c"))
        .arg(root.join("std/runtime/net.c"))
        .args([
            "/Fe:parcel-runtime.exe",
            "/link",
            "ws2_32.lib",
            "/INCREMENTAL:NO",
            "/DYNAMICBASE",
            "/FIXED:NO",
            "/EXPORT:parcel_entry,DATA",
            "/EXPORT:parcel_code,DATA",
            "/EXPORT:parcel_data,DATA",
            "/EXPORT:parcel_fixups,DATA",
            "/EXPORT:write=parcel_write",
        ]);
    for &name in RUNTIME_SYMBOLS.iter().chain(CRT_SYMBOLS) {
        if name != "write" {
            cl.arg(format!("/EXPORT:{name}"));
        }
    }
    let result = cl.status().expect("failed to invoke cl.exe");
    assert!(result.success(), "Windows runtime build failed: {result}");
}
