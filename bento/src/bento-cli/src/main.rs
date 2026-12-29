use anyhow::{Context, Result, ensure};
use ariadne::{Config, IndexType, Label, Report, ReportKind, Source};
use clap::{Parser, Subcommand};
use std::{fs, path::PathBuf, process::Command};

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

fn main() -> Result<()> {
    let action = Cli::parse().command;
    let path = match &action {
        Action::Check { source } | Action::Build { source, .. } | Action::Run { source } => source,
    };
    let source =
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut sources = bento_driver::Sources::default();
    let functions = bento_driver::check_file(
        path,
        source,
        &mut sources,
        matches!(action, Action::Check { .. }),
    )
    .map_err(|(span, message)| {
        let (source, span) = sources.locate(span);
        let file = source.path.display().to_string();
        let location = (file.as_str(), span.start..span.end);
        let _ = Report::build(ReportKind::Error, location.clone())
            .with_config(Config::default().with_index_type(IndexType::Byte))
            .with_message(sources.diagnostic(message))
            .with_label(Label::new(location).with_message("here"))
            .finish()
            .eprint((file.as_str(), Source::from(&source.text)));
        anyhow::anyhow!("compilation failed")
    })?;
    match action {
        Action::Check { .. } => Ok(()),
        Action::Build { source, output } => {
            let output =
                output.unwrap_or_else(|| source.with_extension(std::env::consts::EXE_EXTENSION));
            if output.exists() {
                ensure!(
                    {
                        let target = output.canonicalize()?;
                        sources.paths().all(|p| p != target)
                    },
                    "output would overwrite source"
                );
            }
            bento_driver::build(&functions, &output)
        }
        Action::Run { .. } => {
            let dir = tempfile::tempdir()?;
            let output = dir
                .path()
                .join("program")
                .with_extension(std::env::consts::EXE_EXTENSION);
            bento_driver::build(&functions, &output)?;
            let status = Command::new(output).status()?;
            ensure!(status.success(), "program exited with {status}");
            Ok(())
        }
    }
}
