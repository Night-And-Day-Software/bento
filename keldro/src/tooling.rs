use anyhow::{Result, anyhow, ensure};
use keldro::{
    driver::Sources,
    lexer::{Token, lex},
};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    time::Instant,
};

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Kind {
    Ast,
    Hir,
    Mir,
    Clif,
}

fn diagnostic((span, msg): keldro::ast::Error) -> anyhow::Error {
    anyhow!("at byte {}: {msg}", span.start)
}

pub fn emit(
    kind: Kind,
    path: &Path,
    source: String,
    sources: &mut Sources,
    optimize: bool,
) -> Result<()> {
    let program = sources.load(path, source).map_err(diagnostic)?;
    if matches!(kind, Kind::Ast) {
        println!("{program:#?}");
        return Ok(());
    }
    let functions = keldro::hir::resolve_module(&program, false).map_err(diagnostic)?;
    if matches!(kind, Kind::Hir) {
        println!("{functions:#?}");
        return Ok(());
    }
    let mir = keldro::mir::check(functions).map_err(diagnostic)?;
    if matches!(kind, Kind::Clif) {
        print!("{}", keldro::codegen::cranelift_ir(&mir, optimize)?);
    } else {
        for (id, body) in mir.bodies().iter().enumerate() {
            println!("fn {id} {} {:?}", body.name, body.slots);
            for (i, inst) in body.code.iter().enumerate() {
                println!("  {i}: {inst:?}");
            }
        }
    }
    Ok(())
}

pub fn bench(path: &Path, iterations: u32) -> Result<()> {
    let mut total = std::time::Duration::ZERO;
    let mut best = std::time::Duration::MAX;
    for i in 1..=iterations {
        let start = Instant::now();
        let status = Command::new(path).stdout(Stdio::null()).status()?;
        let elapsed = start.elapsed();
        ensure!(status.success(), "iteration {i} exited with {status}");
        total += elapsed;
        best = best.min(elapsed);
    }
    println!(
        "{iterations} runs, mean {:.3} ms, min {:.3} ms",
        total.as_secs_f64() * 1000.0 / iterations as f64,
        best.as_secs_f64() * 1000.0
    );
    Ok(())
}

fn spaced(t: &Token) -> bool {
    use Token::*;
    matches!(
        t,
        Assign
            | AddAssign
            | SubAssign
            | MulAssign
            | DivAssign
            | RemAssign
            | Equal
            | NotEqual
            | And
            | Or
            | Plus
            | Slash
            | Percent
            | Le
            | Shl
            | Caret
            | Arrow
    )
}

pub fn format_file(path: &Path, source: &str, check: bool) -> Result<()> {
    use Token::*;
    keldro::parser::parse_at(source, 0).map_err(diagnostic)?;
    let tokens = lex(source).map_err(diagnostic)?;
    let mut out = String::new();
    let mut depth = 0usize;
    let mut cursor = 0;
    let mut binary = false;
    let mut previous: Option<&Token> = None;
    for (token, span) in &tokens {
        let raw = &source[span.start..span.end];
        let gap = &source[cursor..span.start];
        let infix = matches!(token, Minus | Star)
            && matches!(
                previous,
                Some(Id(_) | Number(_) | Decimal(_) | Close | RightBracket)
            );
        if matches!(token, End) {
            depth = depth.saturating_sub(1);
        }
        // Logos skips comments. Copy those gaps verbatim, including block interiors.
        if !gap.trim().is_empty() {
            out.push_str(gap.trim_end_matches([' ', '\t', '\r']));
            if raw != "\n" && !out.ends_with('\n') {
                out.push(' ');
            }
        }
        if raw != "\n" {
            if out.is_empty() || out.ends_with('\n') {
                out.push_str(&"    ".repeat(depth));
            } else if gap.trim().is_empty()
                && !matches!(token, Comma | Sep | Close | RightBracket | Dot | Colon)
                && !matches!(previous, Some(Open | LeftBracket | Dot))
                && !(matches!(token, End) && matches!(previous, Some(Begin)))
                && (!gap.is_empty()
                    || binary
                    || infix
                    || spaced(token)
                    || previous.is_some_and(spaced)
                    || matches!(previous, Some(Comma | Sep | Begin | End))
                    || matches!(token, Begin | End))
            {
                out.push(' ');
            }
        }
        out.push_str(raw);
        if matches!(token, Begin) {
            depth += 1;
        }
        cursor = span.end;
        binary = infix;
        previous = Some(token);
    }
    out.push_str(source[cursor..].trim_end());
    let formatted = format!("{}\n", out.trim_end());
    if formatted == source {
        return Ok(());
    }
    let after = lex(&formatted).map_err(diagnostic)?;
    let significant = |t: &Token| !matches!(t, Sep);
    ensure!(
        tokens
            .iter()
            .map(|p| &p.0)
            .filter(|t| significant(t))
            .eq(after.iter().map(|p| &p.0).filter(|t| significant(t))),
        "formatting changed tokens"
    );
    keldro::parser::parse_at(&formatted, 0).map_err(diagnostic)?;
    ensure!(!check, "needs formatting: {}", path.display());
    fs::write(path, formatted)?;
    Ok(())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn document(path: &Path, source: &str, output: Option<&Path>) -> Result<()> {
    let module = keldro::parser::parse_at(source, 0).map_err(diagnostic)?;
    let title = escape(&path.display().to_string());
    let mut html = format!(
        "<!doctype html><meta charset=utf-8><title>{title}</title><style>body{{max-width:54rem;margin:4rem auto;padding:0 1rem;font:16px/1.6 system-ui}}pre{{white-space:pre-wrap;background:#edf3f6;padding:1rem}}</style><h1>{title}</h1>"
    );
    let mut names = module.exports;
    for f in &module.program.functions {
        if f.name.1.start == f.name.1.end {
            continue;
        }
        if let Some(owner) = &f.owner {
            if f.public && names.iter().any(|n| &n.0 == owner) {
                names.push(f.name.clone());
            }
        } else if f.name.0 == "main" && !f.public {
            names.push(f.name.clone());
        }
    }
    names.sort_by_key(|n| n.1.start);
    for (name, span) in names {
        let start = source[..span.start]
            .rfind(['\n', ';', '{', '}'])
            .map_or(0, |i| i + 1);
        let mut docs = source[..start]
            .lines()
            .rev()
            .map_while(|line| line.trim().strip_prefix("---").map(str::trim))
            .collect::<Vec<_>>();
        docs.reverse();
        let end = source[span.end..]
            .find(['{', '\n', ';'])
            .map_or(source.len(), |i| span.end + i);
        let signature = source[start..end].trim();
        html.push_str(&format!(
            "<h2>{}</h2><pre>{}</pre><p>{}</p>",
            escape(&name),
            escape(signature),
            escape(&docs.join(" "))
        ));
    }
    let default = path.with_extension("html");
    let dest = output.unwrap_or(&default);
    ensure!(dest != path, "output would overwrite source");
    ensure!(
        dest.extension().is_some_and(|e| e == "html" || e == "htm"),
        "documentation output must be HTML"
    );
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = tempfile::NamedTempFile::new_in(parent)?;
    fs::write(temp.path(), html)?;
    temp.persist(dest)?;
    println!("{}", dest.display());
    Ok(())
}
