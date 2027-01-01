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
    let dir = tempfile::tempdir()?;
    let obj = dir.path().join("program.o");
    fs::write(&obj, object)?;
    let status = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .arg(obj)
        .args(
            libraries
                .paths
                .iter()
                .flat_map(|p| [std::ffi::OsStr::new("-L"), p.as_os_str()]),
        )
        .args(libraries.names.iter().map(|n| format!("-l{n}")))
        .arg("-lm")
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
