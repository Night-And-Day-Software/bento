mod codegen;
mod hir;
mod mir;
mod syntax;

use anyhow::{Context, Result, ensure};
use ariadne::{Config, IndexType, Label, Report, ReportKind, Source};
use clap::{Parser, Subcommand};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Parser)]
#[command(name = "bento", version)]
struct Cli {
    #[command(subcommand)]
    command: Action,
}
#[derive(Subcommand)]
enum Action {
    /// Analyze a Bento source file without generating code.
    Check { source: PathBuf },
    /// Compile and link a native executable.
    Build {
        source: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Compile and execute a temporary binary.
    Run { source: PathBuf },
}

fn link(object: Vec<u8>, output: &Path) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let obj = dir.path().join("program.o");
    let runtime = dir.path().join("io.c");
    fs::write(&obj, object)?;
    fs::write(&runtime, include_str!("../../../runtime/io.c"))?;
    let status = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .arg(obj)
        .arg(runtime)
        .arg("-o")
        .arg(output)
        .status()
        .context("failed to invoke C linker driver")?;
    ensure!(status.success(), "link failed with {status}");
    Ok(())
}

fn main() -> Result<()> {
    let action = Cli::parse().command;
    let path = match &action {
        Action::Check { source } | Action::Build { source, .. } | Action::Run { source } => source,
    };
    let source =
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let functions = syntax::parse(&source)
        .and_then(|p| hir::resolve(&p))
        .and_then(mir::check)
        .map_err(|(span, message)| {
            let file = path.display().to_string();
            let location = (file.as_str(), span.start..span.end);
            let _ = Report::build(ReportKind::Error, location.clone())
                .with_config(Config::default().with_index_type(IndexType::Byte))
                .with_message(&message)
                .with_label(Label::new(location).with_message("here"))
                .finish()
                .eprint((file.as_str(), Source::from(&source)));
            anyhow::anyhow!("compilation failed")
        })?;
    match action {
        Action::Check { .. } => Ok(()),
        Action::Build { source, output } => {
            let output =
                output.unwrap_or_else(|| source.with_extension(std::env::consts::EXE_EXTENSION));
            if output.exists() {
                ensure!(
                    source.canonicalize()? != output.canonicalize()?,
                    "output would overwrite source"
                );
            }
            link(codegen::object(&functions)?, &output)
        }
        Action::Run { .. } => {
            let dir = tempfile::tempdir()?;
            let output = dir
                .path()
                .join("program")
                .with_extension(std::env::consts::EXE_EXTENSION);
            link(codegen::object(&functions)?, &output)?;
            let status = Command::new(output).status()?;
            ensure!(status.success(), "program exited with {status}");
            Ok(())
        }
    }
}
