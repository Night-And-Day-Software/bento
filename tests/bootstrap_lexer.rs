use std::{fs, path::Path, process::Command};

fn compare(exe: &Path, path: &Path) {
    let source = fs::read_to_string(path).unwrap();
    let expected = match parcel::lexer::lex(&source) {
        Ok(tokens) => tokens
            .into_iter()
            .map(|(token, span)| {
                let debug = format!("{token:?}");
                let kind = debug.split('(').next().unwrap();
                format!("{kind} {} {}", span.start, span.end)
            })
            .collect::<Vec<_>>(),
        Err((span, message)) => {
            let kind = if message == "unterminated multiline comment" {
                "UnterminatedComment"
            } else {
                "Invalid"
            };
            vec![format!("{kind} {} {}", span.start, span.end)]
        }
    };
    let run = Command::new(exe)
        .env("PARCEL_SOURCE", path)
        .output()
        .unwrap();
    assert!(run.status.success(), "{path:?}: {run:?}");
    let output = String::from_utf8(run.stdout).unwrap();
    let actual: Vec<_> = output.lines().collect();
    for i in 0..expected.len().max(actual.len()) {
        assert_eq!(
            actual.get(i).copied(),
            expected.get(i).map(String::as_str),
            "{path:?} token {i}, source begins {:?}",
            source.chars().take(60).collect::<String>()
        );
    }
}

fn corpus(exe: &Path, dir: &Path) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            corpus(exe, &path);
        } else if path.extension().is_some_and(|ext| ext == "parcel")
            && !path.ends_with("package.parcel")
        {
            compare(exe, &path);
        }
    }
}

#[test]
fn parcel_matches_logos() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir
        .path()
        .join("lexer")
        .with_extension(std::env::consts::EXE_EXTENSION);
    assert!(
        Command::new(env!("CARGO_BIN_EXE_parcel"))
            .args(["build", "compiler/drivers/main.parcel", "-o"])
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    for root in ["examples", "std", "compiler"] {
        corpus(&exe, Path::new(root));
    }
    let path = dir.path().join("case.parcel");
    for source in [
        "",
        "--[a\nb]--\r\n--- doc\n; --",
        "a --[missing",
        "0..=2 1.2e-3 2E+7 4e 1. 0..1 3e+ 4.2e-",
        "000340282366920938463463374607431768211455",
        "340282366920938463463374607431768211456",
        "9999999999999999999999999999999999999999999999.0",
        r#""{f("}", '{')}" "{{}}" "escaped \" quote" "{" "#,
        r#"'é' '🦀' '\n' '\t' '\r' '\0' '\'' '\\'"#,
        "'abc'",
        "''",
        "'\\q'",
        "'x",
        "🦀",
        "'éx'",
        "'\\nx",
        "0e- 1e+ 1.2E+ 3e1e3 1...3",
        "class self unsafe extern test none impl struct string int _0",
        "x $",
        "\"bad\n",
        "\"bad\\",
        "@bakeX @bak @ . .. ..= <= >= << >> &= |= && || ^ ~ ! != == ->",
    ] {
        fs::write(&path, source).unwrap();
        compare(&exe, &path);
    }
}
