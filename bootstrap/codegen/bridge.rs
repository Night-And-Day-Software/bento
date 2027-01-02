//! Delegate C aggregate classification and default variadic promotions to CC.
//! Parcel passes flattened leaves and a caller-owned result buffer to each shim.
use crate::{
    ast::Ty,
    hir::{CImport, CType},
    mir::Body,
};
use anyhow::{Context, Result, ensure};
use std::{fmt::Write, fs, process::Command};

fn scalar(t: Ty) -> &'static str {
    match t {
        Ty::I8 => "int8_t",
        Ty::U8 => "uint8_t",
        Ty::I16 => "int16_t",
        Ty::U16 => "uint16_t",
        Ty::I32 => "int32_t",
        Ty::U32 => "uint32_t",
        Ty::Int => "int64_t",
        Ty::U64 => "uint64_t",
        Ty::Isize => "intptr_t",
        Ty::Usize => "uintptr_t",
        Ty::F32 => "float",
        Ty::F64 => "double",
        Ty::Ptr(_) => "void *",
        _ => unreachable!("validated C signature"),
    }
}

fn slot(t: Ty) -> &'static str {
    if t.integer() {
        if t.signed() { "int64_t" } else { "uint64_t" }
    } else {
        scalar(t)
    }
}

fn declaration(src: &mut String, t: &CType, id: usize, index: usize) -> String {
    match t {
        CType::Scalar(t) => scalar(*t).into(),
        CType::Struct(fields) => {
            let name = format!("record_{id}_{index}");
            write!(src, "typedef struct {{").unwrap();
            for (i, t) in fields.iter().enumerate() {
                write!(src, "{} f{i};", scalar(*t)).unwrap();
            }
            writeln!(src, "}} {name};").unwrap();
            name
        }
    }
}

fn shim(src: &mut String, c: &CImport, id: usize) {
    let mut params = vec![];
    let mut args = vec![];
    let mut prototype = vec![];
    for (i, t) in c.params.iter().enumerate() {
        let name = declaration(src, t, id, i);
        if i < c.fixed.unwrap_or(c.params.len()) {
            prototype.push(name.clone());
        }
        match t {
            CType::Scalar(t) => {
                params.push(format!("{} a{i}", slot(*t)));
                args.push(format!("({name})a{i}"));
            }
            CType::Struct(fields) => {
                let mut values = vec![];
                for (j, t) in fields.iter().enumerate() {
                    params.push(format!("{} a{i}_{j}", slot(*t)));
                    values.push(format!("a{i}_{j}"));
                }
                args.push(format!("({name}){{{}}}", values.join(",")));
            }
        }
    }
    if c.fixed.is_some() {
        prototype.push("...".into());
    }
    if prototype.is_empty() {
        prototype.push("void".into());
    }
    let result = c
        .result
        .as_ref()
        .map(|t| declaration(src, t, id, c.params.len()))
        .unwrap_or_else(|| "void".into());
    writeln!(
        src,
        "extern {result} target_{id}({}) __asm__(\"{}\");",
        prototype.join(","),
        if cfg!(target_vendor = "apple") {
            format!("_{}", c.symbol)
        } else {
            c.symbol.clone()
        }
    )
    .unwrap();
    let ret = match &c.result {
        Some(CType::Struct(_)) => {
            params.push("unsigned char *out".into());
            "void"
        }
        Some(CType::Scalar(t)) => slot(*t),
        None => "void",
    };
    writeln!(src, "{ret} parcel_bridge_{id}({}) {{", params.join(",")).unwrap();
    let call = format!("target_{id}({})", args.join(","));
    match &c.result {
        Some(CType::Struct(fields)) => {
            writeln!(src, "{result} r={call};").unwrap();
            for (j, t) in fields.iter().enumerate() {
                writeln!(
                    src,
                    "{} v{j}=r.f{j}; memcpy(out+{}, &v{j}, sizeof v{j});",
                    slot(*t),
                    16 * j
                )
                .unwrap();
            }
        }
        Some(_) => writeln!(src, "return {call};").unwrap(),
        None => writeln!(src, "{call};").unwrap(),
    }
    src.push_str("}\n");
}

pub(super) fn combine(object: Vec<u8>, functions: &[Body]) -> Result<Vec<u8>> {
    if crate::linker::standalone_enabled() {
        ensure!(
            !functions
                .iter()
                .any(|f| f.foreign.as_ref().is_some_and(CImport::needs_bridge)),
            "C aggregate and variadic imports require an explicit CC driver"
        );
        return Ok(object);
    }
    let mut src = String::new();
    if functions.iter().any(|f| {
        f.foreign
            .as_ref()
            .is_some_and(|c| c.symbol.starts_with("bt_net_"))
    }) {
        src.push_str(include_str!("../../std/runtime/net.c"));
    }
    for (i, f) in functions.iter().enumerate() {
        if let Some(c) = &f.foreign
            && c.needs_bridge()
        {
            if src.is_empty() {
                src.push_str("#include <stdint.h>\n#include <string.h>\n");
            }
            shim(&mut src, c, i);
        }
    }
    if functions.iter().any(|f| {
        f.foreign
            .as_ref()
            .is_some_and(|c| c.symbol.starts_with("bt_host_"))
    }) {
        src.push_str(include_str!("../../std/runtime/host.c"));
    } else {
        src.push_str("\n#include \"heap.c\"\n");
    }
    let dir = tempfile::tempdir()?;
    fs::write(
        dir.path().join("heap.c"),
        include_str!("../../std/runtime/heap.c"),
    )?;
    fs::write(dir.path().join("program.o"), object)?;
    fs::write(dir.path().join("bridge.c"), src)?;
    let output = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .current_dir(dir.path())
        .args([
            "-fPIC",
            "-nostdlib",
            "-r",
            "program.o",
            "bridge.c",
            "-o",
            "combined.o",
        ])
        .output()
        .context("could not invoke C compiler for FFI bridge")?;
    ensure!(
        output.status.success(),
        "C ABI bridge failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(fs::read(dir.path().join("combined.o"))?)
}
