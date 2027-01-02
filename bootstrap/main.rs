mod incremental;
mod tooling;
use anyhow::{Context, Result, ensure};
use ariadne::{Config, IndexType, Label, Report, ReportKind, Source};
use clap::{Parser, Subcommand};
use parcel::driver::Mode;
use parcel::package as project;
use project::{Edit, Project};
use std::{fs, path::PathBuf, process::Command};

#[derive(Parser)]
#[command(name = "parcel", version)]
struct Cli {
    #[command(subcommand)]
    command: Action,
    #[arg(long, global = true)]
    release: bool,
    /// Include DWARF source locations.
    #[arg(short = 'g', long, global = true)]
    debug: bool,
    /// Report incremental compilation statistics.
    #[arg(short, long, global = true)]
    verbose: bool,
    /// Ignore the incremental cache.
    #[arg(long, global = true)]
    no_incremental: bool,
    #[command(flatten)]
    libraries: parcel::linker::Libraries,
}
#[derive(Subcommand)]
enum Action {
    /// Create a new package.
    New {
        path: PathBuf,
        #[arg(long)]
        lib: bool,
        /// Entry source file, relative to the package.
        #[arg(long)]
        entry: Option<PathBuf>,
    },
    /// Initialize the current directory.
    Init {
        #[arg(long)]
        lib: bool,
        /// Entry source file, relative to the package.
        #[arg(long)]
        entry: Option<PathBuf>,
    },
    /// Resolve and add a package.
    Add {
        name: String,
        #[arg(long)]
        path: Option<PathBuf>,
        #[arg(long)]
        version: Option<String>,
    },
    Remove {
        name: String,
    },
    /// Remove generated package binaries and incremental caches.
    Clean,
    /// Normalize indentation and spacing, or check without writing.
    Fmt {
        source: Option<PathBuf>,
        #[arg(long)]
        check: bool,
    },
    /// Generate HTML documentation for source declarations.
    Doc {
        source: Option<PathBuf>,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Print compiler intermediate representations.
    Emit {
        source: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "mir")]
        kind: tooling::Kind,
    },
    /// Time repeated executions of a compiled program, including startup.
    Bench {
        source: Option<PathBuf>,
        #[arg(long, default_value_t=10, value_parser=clap::value_parser!(u32).range(1..))]
        iterations: u32,
    },
    /// Analyze a Parcel source file without generating code.
    Check {
        source: Option<PathBuf>,
    },
    /// Run test blocks declared in a Parcel source file.
    Test {
        source: Option<PathBuf>,
    },
    /// Compile and link a native executable.
    Build {
        source: Option<PathBuf>,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Compile and execute a temporary binary.
    Run {
        source: Option<PathBuf>,
        /// Arguments for the program after --.
        #[arg(last = true)]
        args: Vec<std::ffi::OsString>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let action = &cli.command;
    let source = match action {
        Action::New { path, lib, entry } => {
            return project::init(path, true, *lib, entry.as_deref());
        }
        Action::Init { lib, entry } => {
            return project::init(std::path::Path::new("."), false, *lib, entry.as_deref());
        }
        Action::Add {
            name,
            path,
            version,
        } => {
            return Project::open(
                &project::root()?,
                Some(Edit::Add(name.clone(), path.clone(), version.clone())),
            )
            .map(drop);
        }
        Action::Remove { name } => {
            return Project::open(&project::root()?, Some(Edit::Remove(name.clone()))).map(drop);
        }
        Action::Clean => return project::clean(&project::root()?),
        Action::Fmt { source, .. }
        | Action::Doc { source, .. }
        | Action::Emit { source, .. }
        | Action::Bench { source, .. }
        | Action::Check { source }
        | Action::Test { source }
        | Action::Build { source, .. }
        | Action::Run { source, .. } => source,
    };
    if let Some(path) = source {
        let project = path
            .canonicalize()
            .ok()
            .and_then(|p| project::find(&p))
            .map(|root| Project::inspect(&root))
            .transpose()?;
        return execute(action, path, project.as_ref(), cli.release, None, &cli);
    }
    let root = project::root()?;
    let project = if matches!(action, Action::Fmt { .. } | Action::Doc { .. }) {
        Project::inspect(&root)?
    } else {
        Project::open(&root, None)?
    };
    let optimize = if cli.release {
        project.release
    } else {
        project.dev
    };
    let mut files = vec![project.entry.clone()];
    if matches!(action, Action::Test { .. } | Action::Fmt { .. }) {
        project::suites(&root.join("src"), &mut files)?;
        project::suites(&root.join("tests"), &mut files)?;
        files.sort();
        files.dedup();
    }
    let mut failures = 0;
    for file in files {
        let output = if matches!(
            action,
            Action::Run { .. } | Action::Build { output: None, .. }
        ) {
            Some(project::output(&root, &project.name, cli.release, true)?)
        } else {
            None
        };
        if let Err(e) = execute(action, &file, Some(&project), optimize, output, &cli) {
            if !matches!(action, Action::Test { .. } | Action::Fmt { .. }) {
                return Err(e);
            }
            eprintln!("{}: {e:#}", file.display());
            failures += 1;
        }
    }
    ensure!(failures == 0, "{failures} failed files");
    Ok(())
}

fn execute(
    action: &Action,
    path: &std::path::Path,
    project: Option<&Project>,
    optimize: bool,
    artifact: Option<PathBuf>,
    cli: &Cli,
) -> Result<()> {
    let source =
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    match action {
        Action::Fmt { check, .. } => return tooling::format_file(path, &source, *check),
        Action::Doc { output, .. } => return tooling::document(path, &source, output.as_deref()),
        _ => {}
    }
    let mut sources = parcel::driver::Sources::default();
    if let Some(p) = project {
        sources.packages = p.packages.clone();
    }
    if let Action::Emit { kind, .. } = action {
        return tooling::emit(*kind, path, source, &mut sources, optimize);
    }
    let diagnostic = |sources: &parcel::driver::Sources, (span, message): parcel::ast::Error| {
        let (source, span) = sources.locate(span);
        let file = source.path.display().to_string();
        let location = (file.as_str(), span.start..span.end);
        let message = sources.diagnostic(message);
        let report = Report::build(ReportKind::Error, location.clone())
            .with_config(Config::default().with_index_type(IndexType::Byte))
            .with_message(&message);
        let report = if message.starts_with("use of moved ") {
            report
                .with_code("E0382")
                .with_help("borrow the value at the earlier use if you need to keep ownership")
        } else if message.starts_with("conflicting access to borrowed binding") {
            report
                .with_code("E0502")
                .with_help("finish using the earlier reference before this access")
        } else if message.starts_with("expected ") && message.contains(", found ") {
            report
                .with_code("E0301")
                .with_help("make the expression match the expected type")
        } else {
            report
        };
        let _ = report
            .with_label(Label::new(location).with_message("here"))
            .finish()
            .eprint((file.as_str(), Source::from(&source.text)));
        anyhow::anyhow!("compilation failed")
    };
    let run_args = match action {
        Action::Run { args, .. } => args.as_slice(),
        _ => &[],
    };
    let debug = cli.debug
        || (matches!(
            action,
            Action::Build { source: None, .. } | Action::Run { source: None, .. }
        ) && project.is_some_and(|p| p.debug[cli.release as usize]));
    let artifact = match action {
        Action::Build { output, .. } => Some(
            output
                .clone()
                .or(artifact)
                .unwrap_or_else(|| path.with_extension(std::env::consts::EXE_EXTENSION)),
        ),
        _ => artifact,
    };
    let mut state = None;
    let functions = if matches!(action, Action::Build { .. } | Action::Run { .. }) {
        let ast = sources
            .load(path, source)
            .map_err(|e| diagnostic(&sources, e))?;
        if let Some(output) = artifact.as_deref()
            && !cli.no_incremental
            && cli.libraries.is_empty()
        {
            state = incremental::Build::new(output, &sources, optimize, debug);
            if state.as_ref().is_some_and(|s| s.fresh(output)) {
                if cli.verbose {
                    eprintln!("fresh {}", output.display());
                }
                if matches!(action, Action::Run { .. }) {
                    let status = Command::new(output).args(run_args).status()?;
                    ensure!(status.success(), "program exited with {status}");
                }
                return Ok(());
            }
        }
        parcel::hir::resolve_module(&ast, true).and_then(parcel::mir::check)
    } else {
        let mode = match action {
            Action::Check { .. } => Mode::Check,
            Action::Test { .. } => Mode::Test,
            _ => Mode::Build,
        };
        parcel::driver::check_file(path, source, &mut sources, mode)
    }
    .map_err(|e| diagnostic(&sources, e))?;
    let mut build = |program: &parcel::mir::Program, output: &std::path::Path| -> Result<()> {
        let object = parcel::codegen::build_object(
            program,
            optimize,
            debug.then_some(&sources),
            state.as_mut().map(|s| &mut s.cache),
        )?;
        parcel::linker::link_program(program, object, output, &cli.libraries)?;
        if let Some(s) = &state {
            s.save(output);
            if cli.verbose {
                eprintln!(
                    "compiled {} functions, reused {}",
                    s.cache.compiled, s.cache.reused
                );
            }
        }
        Ok(())
    };

    match action {
        Action::Check { .. } => Ok(()),
        Action::Build { .. } => {
            let output = artifact.context("missing build output")?;
            if output.exists() {
                ensure!(
                    {
                        let target = output.canonicalize()?;
                        sources.paths().all(|p| p != target)
                    },
                    "output would overwrite source"
                );
            }
            build(&functions, &output)
        }
        Action::Test { .. } => {
            let tests: Vec<_> = functions
                .bodies()
                .iter()
                .filter_map(|f| f.test.as_deref())
                .collect();
            println!("running {} tests", tests.len());
            let dir = tempfile::tempdir()?;
            let output = dir
                .path()
                .join("tests")
                .with_extension(std::env::consts::EXE_EXTENSION);
            if !tests.is_empty() {
                build(&functions, &output)?;
            }
            let mut failed = 0;
            for (i, name) in tests.iter().enumerate() {
                let status = Command::new(&output)
                    .arg(i.to_string())
                    .status()
                    .with_context(|| format!("cannot launch test {name}"))?;
                if status.success() {
                    println!("test {name} ... ok");
                } else {
                    failed += 1;
                    println!("test {name} ... FAILED ({status})");
                }
            }
            println!("{} passed, {failed} failed", tests.len() - failed);
            ensure!(failed == 0, "test suite failed");
            Ok(())
        }
        Action::Run { .. } | Action::Bench { .. } => {
            let dir = tempfile::tempdir()?;
            let output = artifact.unwrap_or_else(|| {
                dir.path()
                    .join("program")
                    .with_extension(std::env::consts::EXE_EXTENSION)
            });
            build(&functions, &output)?;
            if let Action::Bench { iterations, .. } = action {
                return tooling::bench(&output, *iterations);
            }
            let status = Command::new(output).args(run_args).status()?;
            ensure!(status.success(), "program exited with {status}");
            Ok(())
        }
        _ => unreachable!(),
    }
}
