use parcel::ast::{Span, Ty};
use parcel::lexer::Token;
use serde_json::{Value, json};
use std::ops::Range;

pub struct Document {
    text: String,
    pub version: i64,
    symbols: Vec<Symbol>,
    imports: Vec<Imported>,
}
struct Imported {
    path: String,
    detail: String,
    location: Option<Value>,
}
struct Symbol {
    name: String,
    detail: String,
    kind: u8,
    span: Span,
    scope: Range<usize>,
    owner: Option<String>,
    ty: Option<String>,
    public: bool,
}

// The compiler uses byte offsets. LSP positions count UTF-16 code units.
fn offset(text: &str, pos: &Value) -> Option<usize> {
    let line = pos["line"].as_u64()? as usize;
    let column = pos["character"].as_u64()? as usize;
    let start = if line == 0 {
        0
    } else {
        text.match_indices('\n').nth(line - 1)?.0 + 1
    };
    let content = text[start..].split('\n').next()?.trim_end_matches('\r');
    let mut units = 0;
    for (i, ch) in content.char_indices() {
        if units == column {
            return Some(start + i);
        }
        units += ch.len_utf16();
        if units > column {
            return None;
        }
    }
    Some(start + content.len())
}
fn position(text: &str, index: usize) -> Value {
    let prefix = &text[..text.floor_char_boundary(index)];
    let line = prefix.bytes().filter(|&b| b == b'\n').count();
    let column = prefix.rsplit('\n').next().unwrap().encode_utf16().count();
    json!({"line":line,"character":column})
}
fn range(text: &str, s: Span) -> Value {
    json!({"start":position(text,s.start),"end":position(text,s.end)})
}

const WORDS: &str = "declare extern unsafe ptr ptr_offset cstr test pub type class struct impl enum trait match case const var return if else for in while loop break continue move ref mut self Self true false proof incorrect result as panic void never number i64 Box List Option Result Some None none Ok Err";
fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Option" => "Option<T> contains Some(value) or None.",
        "Result" => "Result<T,E> contains Ok(value) or Err(error).",
        "Some" => "Construct an Option with a value.",
        "None" | "none" => "Construct an empty Option.",
        "Ok" => "Construct a successful Result.",
        "Err" => "Construct a failed Result.",
        "trait" => "A set of required public methods for implementing types.",
        "enum" => "A type with named variants and optional typed payloads.",
        "match" => "Select an exhaustive set of cases for an enum value.",
        "case" => "Bind a variant payload for this arm. Use _ to ignore a value.",
        "proof" => {
            "Boolean contract conditions. Preconditions run on entry and conditions using result run before each normal return."
        }
        "incorrect" => {
            "Handles a failed contract. Every path must return or diverge. A fallback return bypasses this contract."
        }
        "result" => "The candidate return value, evaluated once before checking postconditions.",
        "prevent" => {
            "compile.prevent() rejects known failures during compilation and panics if a runtime check fails. Use alone in incorrect."
        }
        "assert" => "assert(condition, message) in std.compile checks a constant at compile time.",
        "panic" => "panic(message:string) aborts the program without unwinding.",
        "ref" => "Borrow a value. Use ref mut for exclusive access.",
        "move" => "Transfer ownership and invalidate the previous binding.",
        "const" => "An immutable binding that can be initialized once.",
        "var" => "A mutable binding.",
        "int" => "Alias for i64.",
        "number" => "Alias for f64.",
        "format" => {
            "fmt.format(template:string, ...values):string fills {} fields in order. Use {:.2} for two decimal places."
        }
        "to_string" => "fmt.to_string(value):string formats one scalar value.",
        "Box" => "Box<T> owns a single heap value.",
        "List" => "List<T> owns a growable sequence of values.",
        "println" => "io.println(value) prints a scalar followed by a newline.",
        _ => return None,
    })
}
impl Document {
    pub fn new(text: String, version: i64) -> Self {
        let symbols = index(&text);
        Self {
            text,
            version,
            symbols,
            imports: vec![],
        }
    }
    pub fn change(&mut self, changes: &[Value], version: i64) -> Option<()> {
        let mut text = self.text.clone();
        for change in changes {
            let replacement = change["text"].as_str()?;
            if let Some(r) = change.get("range") {
                let start = offset(&text, &r["start"])?;
                let end = offset(&text, &r["end"])?;
                if end < start {
                    return None;
                }
                text.replace_range(start..end, replacement);
            } else {
                text = replacement.into()
            }
        }
        *self = Self::new(text, version);
        Some(())
    }
    pub fn diagnostics(&mut self, uri: &str) -> Vec<Value> {
        let path = local_path(uri).unwrap_or_else(|| std::path::PathBuf::from("untitled.parcel"));
        let mut sources = parcel::hir::modules::Sources::default();
        if let Some(root) = parcel::package::find(&path)
            && let Ok(project) = parcel::package::Project::inspect(&root)
        {
            sources.packages = project.packages;
        }
        let result = sources
            .load_with_tests(&path, self.text.clone())
            .and_then(|ast| {
                parcel::hir::resolve_module(&ast, !sources.has_exports && !sources.has_tests)
            })
            .and_then(parcel::mir::check);
        self.imports = sources
            .imported
            .iter()
            .map(|(path, span)| {
                let (file, local) = sources.locate(*span);
                let start = file.text[..local.start].rfind('\n').map_or(0, |i| i + 1);
                let detail = file.text[start..]
                    .split(['{', '\n'])
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                let location = file
                    .path
                    .is_absolute()
                    .then(|| json!({"uri":file_uri(&file.path),"range":range(&file.text,local)}));
                Imported {
                    path: path.clone(),
                    detail,
                    location,
                }
            })
            .collect();
        self.imports
            .extend(sources.builtins.iter().map(|(path, name)| Imported {
                path: path.clone(),
                detail: help(name).unwrap_or(name).into(),
                location: None,
            }));
        match result {
            Ok(_) => vec![],
            Err((span, mut message)) => {
                message = sources.diagnostic(message);
                let (file, local) = sources.locate(span);
                if sources.paths().next() != Some(file.path.as_path()) {
                    let pos = position(&file.text, local.start);
                    message = format!(
                        "{}:{}: {}",
                        file.path.display(),
                        pos["line"].as_u64().unwrap() + 1,
                        message
                    );
                }
                vec![
                    json!({"range":range(&self.text,sources.entry_span(span)),"message":message,"severity":1,"source":"parcel"}),
                ]
            }
        }
    }
    fn lookup(&self, name: &str, at: usize, owner: Option<&str>) -> Option<&Symbol> {
        self.symbols.iter().rev().find(|s| {
            s.name == name
                && s.owner.as_deref() == owner
                && (s.scope.contains(&at) || s.span.start == at)
        })
    }
    fn receiver(&self, prefix: &str, at: usize) -> Option<String> {
        let path = prefix.trim_end().strip_suffix('.')?;
        let path = path.rsplit(|c: char| !ident(c) && c != '.').next()?;
        let mut parts = path.split('.');
        let root = parts.next()?;
        let mut ty = self
            .lookup(root, at, None)
            .and_then(|s| s.ty.clone())
            .unwrap_or_else(|| root.into());
        for member in parts {
            ty = self.lookup(member, at, Some(&ty))?.ty.clone()?
        }
        Some(ty)
    }
    pub fn query(&self, method: &str, uri: &str, pos: &Value) -> Value {
        if method == "textDocument/documentSymbol" {
            return Value::Array(self.symbols.iter().filter(|s|s.kind!=13).map(|s|{
                json!({"name":s.name,"kind":s.kind,"containerName":s.owner,"location":{"uri":uri,"range":range(&self.text,s.span)}})
            }).collect());
        }
        let Some(at) = offset(&self.text, pos) else {
            return Value::Null;
        };
        let start = self.text[..at].trim_end_matches(ident).len();
        let end = self.text.len() - self.text[at..].trim_start_matches(ident).len();
        let word = &self.text[start..end];
        let owner = self.receiver(&self.text[..start], at);
        let prefix = self.text[..start]
            .rsplit(|c: char| !ident(c) && c != '.')
            .next()
            .unwrap_or_default();
        if method == "textDocument/completion" {
            let mut items = vec![];
            if owner.is_none() {
                for name in WORDS
                    .split_whitespace()
                    .chain(Ty::ALL.into_iter().map(Ty::name))
                {
                    items.push(
                        json!({"label":name,"kind":14,"detail":help(name).unwrap_or("Parcel")}),
                    );
                }
            } else if matches!(owner.as_deref(), Some("Option" | "Result")) {
                let variants = if owner.as_deref() == Some("Option") {
                    ["Some", "None"]
                } else {
                    ["Ok", "Err"]
                };
                for name in variants {
                    items.push(json!({"label":name,"kind":20,"detail":help(name)}));
                }
            } else if owner.as_deref() == Some("fmt") && self.lookup("fmt", at, None).is_none() {
                // Completion is commonly requested after a trailing dot, while
                // the incomplete call still prevents module resolution.
                for name in ["format", "to_string"] {
                    items.push(json!({"label":name,"kind":3,"detail":help(name)}));
                }
            } else if owner.as_deref() == Some("io") {
                items.push(json!({"label":"println","kind":3,"detail":help("println")}));
            }
            let current = self.lookup("self", at, None).and_then(|s| s.ty.as_deref());
            for s in &self.symbols {
                if s.owner == owner
                    && s.scope.contains(&at)
                    && (owner.is_none() || s.public || current == owner.as_deref())
                {
                    let kind = match s.kind {
                        11 => 8,
                        10 => 13,
                        22 => 20,
                        5 => 7,
                        6 => 2,
                        8 => 5,
                        12 => 3,
                        _ => 6,
                    };
                    items.push(json!({"label":s.name,"kind":kind,"detail":s.detail}));
                }
            }
            for import in &self.imports {
                if let Some(rest) = import.path.strip_prefix(prefix) {
                    let name = rest.split('.').next().unwrap();
                    if !items.iter().any(|v| v["label"] == name) {
                        items.push(if rest == name {
                            json!({"label":name,"kind":3,"detail":import.detail})
                        } else {
                            json!({"label":name,"kind":9})
                        });
                    }
                }
            }
            return Value::Array(items);
        }
        let symbol = self
            .symbols
            .iter()
            .find(|s| s.span.start == start && s.span.end == end)
            .or_else(|| self.lookup(word, start, owner.as_deref()))
            .or_else(|| {
                let mut variants = self
                    .symbols
                    .iter()
                    .filter(|s| s.kind == 22 && s.name == word);
                let first = variants.next()?;
                (owner.is_none() && variants.next().is_none()).then_some(first)
            });
        let key = format!("{prefix}{word}");
        if symbol.is_none()
            && let Some(import) = self.imports.iter().find(|i| i.path == key)
        {
            if method == "textDocument/definition" {
                return import.location.clone().unwrap_or(Value::Null);
            }
            return json!({"contents":{"kind":"plaintext","value":import.detail},"range":range(&self.text,(start..end).into())});
        }
        if method == "textDocument/definition" {
            return symbol.map_or(
                Value::Null,
                |s| json!({"uri":uri,"range":range(&self.text,s.span)}),
            );
        }
        let detail = symbol.map(|s| s.detail.as_str()).or_else(|| help(word));
        detail.map_or(Value::Null,|value|json!({"contents":{"kind":"plaintext","value":value},"range":range(&self.text,(start..end).into())}))
    }
}
fn ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

// Index tokens independently of parsing, so a partially typed call or method
// still has navigation and completions. Strings and comments are opaque.
fn index(text: &str) -> Vec<Symbol> {
    use Token::*;
    let Ok(tokens) = parcel::lexer::lex(text) else {
        return vec![];
    };
    let end = text.len() + 1;
    let mut closing = vec![end; tokens.len()];
    let mut stack = Vec::new();
    for (i, (token, span)) in tokens.iter().enumerate() {
        match token {
            Begin => stack.push(i),
            End => {
                if let Some(open) = stack.pop() {
                    closing[open] = span.start
                }
            }
            _ => (),
        }
    }
    let token = |i: usize| tokens.get(i).map(|pair| &pair.0);
    let source = |i: usize| tokens.get(i).map(|(_, s)| &text[s.start..s.end]);
    let mut result = vec![];
    let mut class: Option<(String, usize)> = None;
    let mut public_fields = false;
    let mut enumeration = false;
    let mut function: Option<(usize, usize)> = None;
    let mut scopes = vec![];
    for (i, (tok, span)) in tokens.iter().enumerate() {
        if class.as_ref().is_some_and(|(_, e)| span.start >= *e) {
            class = None
        }
        if function.is_some_and(|(_, e)| span.start >= e) {
            function = None
        }
        match tok {
            Begin => scopes.push(closing[i]),
            End => {
                scopes.pop();
            }
            _ => (),
        }
        let Id(name) = tok else { continue };
        if name == "impl" && scopes.is_empty() {
            if let Some(open) =
                (i + 1..tokens.len()).find(|&j| matches!(token(j), Some(Begin | Sep)))
                && token(open) == Some(&Begin)
            {
                let mut depth = 0;
                for j in i + 1..open {
                    match token(j) {
                        Some(Less) => depth += 1,
                        Some(Greater) => depth -= 1,
                        Some(Id(n)) if depth == 0 => class = Some((n.clone(), closing[open])),
                        _ => (),
                    }
                }
                enumeration = false;
            }
            continue;
        }
        let prev = token(i.wrapping_sub(1));
        let public = prev == Some(&Pub);
        let before = i.saturating_sub(1 + usize::from(public));
        let mut owner = None;
        let mut scope = 0..end;
        let mut detail = name.clone();
        let mut ty = None;
        let kind;
        if token(before) == Some(&Declare) && !matches!(name.as_str(), "class" | "struct" | "impl")
            || matches!(prev, Some(Type | Enum | Trait))
            || matches!(source(i.wrapping_sub(1)), Some("class" | "struct"))
        {
            let record = matches!(prev, Some(Type | Enum | Trait))
                || matches!(source(i.wrapping_sub(1)), Some("class" | "struct"));
            let open = (i + 1..tokens.len()).find(|&j| matches!(token(j), Some(Begin | Sep | End)));
            let close = open.map_or(end, |j| {
                if token(j) == Some(&Begin) {
                    closing[j]
                } else {
                    tokens[j].1.start
                }
            });
            let stop = open.map_or(text.len(), |j| tokens[j].1.start);
            if record {
                public_fields = prev == Some(&Type);
                class = Some((name.clone(), close));
                enumeration = prev == Some(&Enum);
                kind = if enumeration {
                    10
                } else if prev == Some(&Trait) {
                    11
                } else {
                    5
                };
                ty = Some(name.clone());
            } else {
                owner = class.as_ref().map(|(n, _)| n.clone());
                kind = if owner.is_some() { 6 } else { 12 };
                function = Some((stop, close));
            }
            detail = format!(
                "declare {}",
                text[tokens[before].1.start..stop]
                    .trim()
                    .trim_start_matches("declare ")
            );
        } else if enumeration && class.is_some() {
            if !matches!(prev, Some(Begin | Sep)) {
                continue;
            }
            kind = 22;
            owner = class.as_ref().map(|(n, _)| n.clone());
            let stop = (i + 1..tokens.len())
                .find(|&j| matches!(token(j), Some(Sep | End)))
                .map_or(text.len(), |j| tokens[j].1.start);
            detail = text[span.start..stop].trim().into();
        } else if name == "self"
            && matches!(token(i + 1), Some(Comma | Close))
            && let Some((open, close)) = function
            && span.start < open
            && let Some((target, _)) = &class
        {
            kind = 13;
            scope = span.start..close;
            ty = Some(target.clone());
            let mode = match prev {
                Some(Ref) => "ref ",
                Some(Mut) => "ref mut ",
                _ => "",
            };
            detail = format!("self:{mode}{target}");
        } else if matches!(prev, Some(Var | Const | For))
            || token(i + 1) == Some(&Colon)
                && (function.is_some_and(|(open, _)| span.start < open)
                    || function.is_none() && class.is_some())
        {
            if let Some((_, close)) = function {
                kind = 13;
                scope = span.start..close.min(scopes.last().copied().unwrap_or(end));
            } else {
                kind = 8;
                owner = class.as_ref().map(|(n, _)| n.clone());
            }
            if token(i + 1) == Some(&Colon) {
                let mut j = i + 2;
                while matches!(token(j), Some(Ref | Mut)) {
                    j += 1
                }
                if token(j) == Some(&At) {
                    j += 2
                }
                ty = source(j).map(|t| {
                    if t == "Self" {
                        class.as_ref().map_or(t, |c| c.0.as_str()).to_owned()
                    } else {
                        t.into()
                    }
                });
                if let Some((_, last)) = tokens.get(j) {
                    detail = text[span.start..last.end].into()
                }
            } else if token(i + 1) == Some(&Assign) {
                ty = match token(i + 2) {
                    Some(Number(_)) => Some("int".into()),
                    Some(Decimal(_)) => Some("number".into()),
                    Some(True | False) => Some("boolean".into()),
                    Some(Text(_)) => Some("string".into()),
                    Some(Char(_)) => Some("char".into()),
                    Some(Id(n)) if matches!(token(i + 3), Some(Dot | Begin)) => Some(n.clone()),
                    _ => None,
                };
                if let Some(t) = &ty {
                    detail = format!("{name}:{t}")
                }
            }
        } else {
            continue;
        }
        result.push(Symbol {
            name: name.clone(),
            detail,
            kind,
            span: *span,
            scope,
            owner,
            ty,
            public: public || kind == 22 || kind == 8 && public_fields,
        });
    }
    result
}

fn local_path(uri: &str) -> Option<std::path::PathBuf> {
    let mut bytes = uri.strip_prefix("file://")?.bytes();
    let mut result = vec![];
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hi = (bytes.next()? as char).to_digit(16)?;
            let lo = (bytes.next()? as char).to_digit(16)?;
            result.push((hi * 16 + lo) as u8);
        } else {
            result.push(b);
        }
    }
    Some(String::from_utf8(result).ok()?.into())
}

fn file_uri(path: &std::path::Path) -> String {
    use std::fmt::Write;
    let mut uri = String::from("file://");
    for b in path.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            uri.push(b as char)
        } else {
            write!(uri, "%{b:02X}").unwrap();
        }
    }
    uri
}
