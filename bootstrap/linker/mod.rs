#[cfg(any(parcel_standalone, test))]
mod arm64;
#[cfg(any(parcel_standalone, test))]
mod coff;
#[cfg(any(all(parcel_standalone, target_os = "macos"), test))]
mod sign;
#[cfg(parcel_standalone)]
mod standalone;

pub(crate) fn standalone_enabled() -> bool {
    cfg!(parcel_standalone) && std::env::var_os("CC").is_none()
}

use anyhow::{Context, Result, ensure};
use std::{fs, path::Path, process::Command};
#[derive(Default, clap::Args)]
pub struct Libraries {
    /// Search this directory for native libraries.
    #[arg(short = 'L', long = "library-path", global = true)]
    paths: Vec<std::path::PathBuf>,
    /// Link a native library by name.
    #[arg(short = 'l', long = "link", global = true)]
    names: Vec<String>,
}

impl Libraries {
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty() && self.names.is_empty()
    }
}
pub fn link(object: Vec<u8>, output: &Path) -> Result<()> {
    link_with(object, output, &Libraries::default())
}
pub fn link_with(object: Vec<u8>, output: &Path, libraries: &Libraries) -> Result<()> {
    link_object(object, output, libraries, false)
}

/// Preserve the platform CRT for native libraries and user C imports.
pub fn link_program(
    program: &crate::mir::Program,
    object: Vec<u8>,
    output: &Path,
    libraries: &Libraries,
) -> Result<()> {
    let native = cfg!(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_env = "gnu"
    )) && libraries.is_empty()
        && program.bodies().iter().all(|body| body.foreign.is_none());
    link_object(object, output, libraries, native)
}

fn link_object(object: Vec<u8>, output: &Path, libraries: &Libraries, native: bool) -> Result<()> {
    #[cfg(parcel_standalone)]
    if standalone_enabled() {
        ensure!(
            libraries.is_empty(),
            "native libraries require an explicit CC driver"
        );
        return standalone::link(&object, output);
    }
    let dir = tempfile::tempdir()?;
    let obj = dir.path().join("program.o");
    fs::write(&obj, object)?;
    let mut cc = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()));
    // Ubuntu 24.04's AArch64 BFD linker crashes on the semantic checker.
    // Keep the host driver for CRT selection and use LLD for final linking.
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    cc.arg("-fuse-ld=lld");
    if native {
        let entry = dir.path().join("start.S");
        fs::write(&entry, include_bytes!("../../std/runtime/start.S"))?;
        cc.args(["-nostdlib", "-static-pie"]).arg(entry);
    }
    let status = cc
        .arg(obj)
        .args(
            libraries
                .paths
                .iter()
                .flat_map(|p| [std::ffi::OsStr::new("-L"), p.as_os_str()]),
        )
        .args(libraries.names.iter().map(|n| format!("-l{n}")))
        .args((!native).then_some("-lm"))
        .args(if cfg!(windows) {
            Some("-lws2_32")
        } else {
            None
        })
        .arg("-o")
        .arg(output)
        .status()
        .context("failed to invoke C linker driver")?;
    ensure!(status.success(), "link failed with {status}");
    Ok(())
}
