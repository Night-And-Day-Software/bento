//! The `package.parcel` manifest. It looks like this:
//!
//! ```text
//! package "hello" {
//!     version = "0.1.0"
//!     entry = "src/main.parcel"
//!     dependencies { mathkit = { path = "../mathkit" } }
//!     profile.dev { optimization = 0 }
//! }
//! ```
//!
//! Values map onto the tables the resolver reads. Edits splice the original
//! text so that comments and layout survive `add` and `remove`.
//! The self-hosted reader in compiler/project/manifest.parcel accepts the same syntax.
use anyhow::{Result, anyhow, bail, ensure};
use std::ops::Range;
use toml_edit::{DocumentMut, InlineTable, Item, Table, Value};

pub const FILE: &str = "package.parcel";

pub struct Manifest {
    pub text: String,
    pub doc: DocumentMut,
    close: usize,
    dependencies_close: Option<usize>,
    dependencies: Vec<(String, Range<usize>)>,
}

/// Quote a string for the manifest.
pub fn quote(text: &str) -> Result<String> {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => {
                ensure!(!c.is_control(), "unsupported character in {text:?}");
                out.push(c);
            }
        }
    }
    out.push('"');
    Ok(out)
}

struct Cursor<'a> {
    text: &'a str,
    at: usize,
}

impl Cursor<'_> {
    fn fail(&self, message: &str) -> anyhow::Error {
        let line = self.text[..self.at].matches('\n').count() + 1;
        anyhow!("{FILE}:{line}: {message}")
    }
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }
    /// Skip blanks and comments. Reports whether a newline or `;` was crossed.
    fn skip(&mut self) -> Result<bool> {
        let mut separated = false;
        loop {
            let rest = self.rest();
            if let Some(body) = rest.strip_prefix("--[") {
                let end = body
                    .find("]--")
                    .ok_or_else(|| self.fail("unterminated comment"))?;
                separated |= body[..end].contains('\n');
                self.at += end + 6;
            } else if rest.starts_with("--") {
                self.at += rest.find('\n').unwrap_or(rest.len());
            } else {
                match rest.bytes().next() {
                    Some(b'\n' | b';') => separated = true,
                    Some(b' ' | b'\t' | b'\r') => {}
                    _ => return Ok(separated),
                }
                self.at += 1;
            }
        }
    }
    fn eat(&mut self, c: char) -> bool {
        let found = self.rest().starts_with(c);
        if found {
            self.at += 1;
        }
        found
    }
    fn expect(&mut self, c: char) -> Result<()> {
        self.skip()?;
        ensure!(self.eat(c), self.fail(&format!("expected '{c}'")));
        Ok(())
    }
    fn word(&mut self) -> Result<String> {
        self.skip()?;
        let mut len = self
            .rest()
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
            .count();
        // A trailing comment is not part of the word.
        if let Some(comment) = self.rest()[..len].find("--") {
            len = comment;
        }
        ensure!(len > 0, self.fail("expected a name"));
        let word = self.rest()[..len].to_owned();
        self.at += len;
        Ok(word)
    }
    fn string(&mut self) -> Result<String> {
        self.expect('"')?;
        let mut out = String::new();
        let mut chars = self.text[self.at..].char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => {
                    self.at += i + 1;
                    return Ok(out);
                }
                '\\' => out.push(match chars.next() {
                    Some((_, '"')) => '"',
                    Some((_, '\\')) => '\\',
                    Some((_, 'n')) => '\n',
                    Some((_, 'r')) => '\r',
                    Some((_, 't')) => '\t',
                    _ => return Err(self.fail("unsupported string escape")),
                }),
                '\n' => break,
                c => out.push(c),
            }
        }
        Err(self.fail("unterminated string"))
    }
    fn value(&mut self) -> Result<Value> {
        self.skip()?;
        if self.rest().starts_with('"') {
            return Ok(self.string()?.into());
        }
        if self.eat('{') {
            let mut table = InlineTable::new();
            loop {
                self.skip()?;
                if self.eat('}') {
                    return Ok(table.into());
                }
                let key = self.word()?;
                self.expect('=')?;
                let value = self.string()?;
                ensure!(
                    table.insert(&key, value.into()).is_none(),
                    self.fail(&format!("duplicate key '{key}'"))
                );
                self.skip()?;
                if !self.eat(',') {
                    self.expect('}')?;
                    return Ok(table.into());
                }
            }
        }
        let word = self.word()?;
        match word.as_str() {
            "true" => Ok(true.into()),
            "false" => Ok(false.into()),
            number => number
                .parse::<i64>()
                .map(Value::from)
                .map_err(|_| self.fail("expected a string, number, boolean or { ... }")),
        }
    }
    /// A field or block must end its line, use `;` or close the enclosing block.
    fn end_item(&mut self) -> Result<()> {
        let separated = self.skip()?;
        ensure!(
            separated || self.rest().starts_with('}'),
            self.fail("expected a newline or ';'")
        );
        Ok(())
    }
}

pub fn parse(text: String) -> Result<Manifest> {
    let mut cursor = Cursor { text: &text, at: 0 };
    ensure!(
        cursor.word()? == "package",
        cursor.fail("expected package \"name\" { ... }")
    );
    let name = cursor.string()?;
    cursor.expect('{')?;
    let mut package = Table::new();
    package.insert("name", toml_edit::value(name));
    let mut dependencies = Table::new();
    let mut profiles = Table::new();
    let mut spans = vec![];
    let mut dependencies_close = None;
    let mut blocks = vec![];
    let close = loop {
        cursor.skip()?;
        let at = cursor.at;
        if cursor.eat('}') {
            break at;
        }
        let mut key = cursor.word()?;
        while cursor.eat('.') {
            key = format!("{key}.{}", cursor.word()?);
        }
        cursor.skip()?;
        if cursor.eat('=') {
            ensure!(
                key != "name",
                cursor.fail("the name belongs in the package header")
            );
            ensure!(!key.contains('.'), cursor.fail("expected a block"));
            let value = cursor.value()?;
            ensure!(
                package.insert(&key, Item::Value(value)).is_none(),
                cursor.fail(&format!("duplicate key '{key}'"))
            );
        } else {
            cursor.expect('{')?;
            ensure!(
                !blocks.contains(&key),
                cursor.fail(&format!("duplicate block '{key}'"))
            );
            blocks.push(key.clone());
            let mut table = Table::new();
            let end = loop {
                cursor.skip()?;
                let start = cursor.at;
                if cursor.eat('}') {
                    break start;
                }
                let field = cursor.word()?;
                cursor.expect('=')?;
                let value = cursor.value()?;
                let span = start..cursor.at;
                ensure!(
                    table.insert(&field, Item::Value(value)).is_none(),
                    cursor.fail(&format!("duplicate key '{field}'"))
                );
                if key == "dependencies" {
                    spans.push((field, span));
                }
                cursor.end_item()?;
            };
            if key == "dependencies" {
                dependencies = table;
                dependencies_close = Some(end);
            } else if let Some(profile) = key.strip_prefix("profile.") {
                profiles.insert(profile, Item::Table(table));
            }
        }
        cursor.end_item()?;
    };
    cursor.skip()?;
    if !cursor.rest().is_empty() {
        bail!(cursor.fail("unexpected text after the package block"));
    }
    let mut doc = DocumentMut::new();
    doc.insert("package", Item::Table(package));
    doc.insert("dependencies", Item::Table(dependencies));
    doc.insert("profile", Item::Table(profiles));
    Ok(Manifest {
        text,
        doc,
        close,
        dependencies_close,
        dependencies: spans,
    })
}

/// Insert indented lines just inside the block that closes at `close`.
fn insert(text: &str, close: usize, lines: &[String]) -> String {
    let start = text[..close].rfind('\n').map_or(0, |i| i + 1);
    let before = &text[start..close];
    let margin: String = before
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    let body: String = lines
        .iter()
        .map(|line| format!("{margin}    {line}\n"))
        .collect();
    if before.trim().is_empty() {
        format!("{}{body}{}", &text[..start], &text[start..])
    } else {
        format!(
            "{}\n{body}{margin}{}",
            text[..close].trim_end_matches([' ', '\t']),
            &text[close..]
        )
    }
}

impl Manifest {
    /// Add a dependency whose value is already written in manifest syntax.
    pub fn add(&self, name: &str, value: &str) -> String {
        let line = format!("{name} = {value}");
        match self.dependencies_close {
            Some(close) => insert(&self.text, close, &[line]),
            None => insert(
                &self.text,
                self.close,
                &["dependencies {".into(), format!("    {line}"), "}".into()],
            ),
        }
    }
    pub fn remove(&self, name: &str) -> Option<String> {
        let (_, span) = self.dependencies.iter().find(|(key, _)| key == name)?;
        let text = &self.text;
        let mut start = span.start;
        let mut end = span.end;
        let line = text[..start].rfind('\n').map_or(0, |i| i + 1);
        let after = text[end..].trim_start_matches([' ', '\t', '\r', ';']);
        let comment = after.starts_with("--") && !after.starts_with("--[");
        if text[line..start].trim().is_empty() && (after.starts_with('\n') || comment) {
            start = line;
            end = text[end..].find('\n').map_or(text.len(), |i| end + i + 1);
        } else {
            end = text.len() - after.len();
        }
        Some(format!("{}{}", &text[..start], &text[end..]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(text: &str) -> Manifest {
        parse(text.into()).unwrap()
    }

    #[test]
    fn reads_fields_blocks_and_comments() {
        let m = edit(
            "--[ header ]--\npackage \"a\" { -- name\n version = \"1.0.0\"; entry = \"x.parcel\"\n dependencies {\n  b = { path = \"../b\", version = \"1\", }\n  c = \"2\"\n }\n profile.dev { optimization = 2; debug = false }\n}\n",
        );
        assert_eq!(m.doc["package"]["name"].as_str(), Some("a"));
        assert_eq!(m.doc["package"]["entry"].as_str(), Some("x.parcel"));
        assert_eq!(m.doc["dependencies"]["c"].as_str(), Some("2"));
        assert_eq!(
            m.doc["dependencies"]["b"]
                .get("path")
                .and_then(Item::as_str),
            Some("../b")
        );
        assert_eq!(
            m.doc["profile"]["dev"]["optimization"].as_integer(),
            Some(2)
        );
    }

    #[test]
    fn rejects_malformed_manifests() {
        for (text, message) in [
            ("[package]\nname = \"a\"", "expected a name"),
            ("package \"a\" { version = \"1\" entry = \"x\" }", "newline"),
            ("package \"a\" { v = \"1\"\n v = \"2\" }", "duplicate key"),
            ("package \"a\" {", "expected a name"),
            ("package \"a\" {} extra", "unexpected text"),
            ("package \"a\" { v = \"\\q\" }", "escape"),
        ] {
            let error = parse(text.into()).err().unwrap().to_string();
            assert!(error.contains(message), "{text}: {error}");
        }
    }

    #[test]
    fn edits_preserve_surrounding_text() {
        let original = "-- app\npackage \"a\" {\n    entry = \"x.parcel\" -- chosen\n}\n";
        let added = edit(original).add("b", "\"1\"");
        assert_eq!(
            added,
            "-- app\npackage \"a\" {\n    entry = \"x.parcel\" -- chosen\n    dependencies {\n        b = \"1\"\n    }\n}\n"
        );
        let both = edit(&added).add("c", "\"2\"");
        assert!(both.contains("        b = \"1\"\n        c = \"2\"\n    }"));
        let one = edit(&both).remove("b").unwrap();
        assert!(one.contains("dependencies {\n        c = \"2\"\n    }"));
        assert!(edit(&one).remove("b").is_none());
        let inline = edit("package \"a\" { dependencies { b = \"1\"; c = \"2\" } }");
        let text = inline.remove("b").unwrap();
        assert_eq!(edit(&text).doc["dependencies"]["c"].as_str(), Some("2"));
        assert!(edit(&inline.add("d", "\"3\"")).remove("d").is_some());
    }
}
