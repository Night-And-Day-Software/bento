use anyhow::{Context, Result, ensure};
use std::{fs, path::Path, process::Command};
pub fn link(object: Vec<u8>, output: &Path) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let obj = dir.path().join("program.o");
    let runtime = dir.path().join("io.o");
    fs::write(&obj, object)?;
    fs::write(&runtime, include_bytes!(concat!(env!("OUT_DIR"), "/io.o")))?;
    let status = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .arg(obj)
        .arg(runtime)
        .arg("-lm")
        .arg("-o")
        .arg(output)
        .status()
        .context("failed to invoke C linker driver")?;
    ensure!(status.success(), "link failed with {status}");
    Ok(())
}
