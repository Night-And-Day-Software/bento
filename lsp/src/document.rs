use bento_ast::{Span, Ty};
use bento_lexer::Token;
use serde_json::{Value, json};
use std::ops::Range;

pub struct Document {
    text: String,
    pub version: i64,
    symbols: Vec<Symbol>,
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

const WORDS: &str = "declare pub type class enum trait match case const var return if else for in while loop break continue move ref mut self Self true false proof incorrect result as panic void never number i64";
fn help(name: &str) -> Option<&'static str> {
    Some(match name {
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
        "panic" => "panic(message:string) aborts the program without unwinding.",
        "ref" => "Borrow a value. Use ref mut for exclusive access.",
        "move" => "Transfer ownership and invalidate the previous binding.",
        "const" => "An immutable binding that can be initialized once.",
        "var" => "A mutable binding.",
        "int" => "Alias for i64.",
        "number" => "Alias for f64.",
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
    pub fn diagnostics(&self) -> Vec<Value> {
        let result = bento_parser::parse(&self.text)
            .and_then(|ast| bento_hir::resolve(&ast))
            .and_then(bento_mir::check);
        match result {
            Ok(_) => vec![],
            Err((span, message)) => vec![
                json!({"range":range(&self.text,span),"message":message,"severity":1,"source":"bento"}),
            ],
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
        if method == "textDocument/completion" {
            let mut items = vec![];
            if owner.is_none() {
                for name in WORDS
                    .split_whitespace()
                    .chain(Ty::ALL.into_iter().map(Ty::name))
                {
                    items.push(
                        json!({"label":name,"kind":14,"detail":help(name).unwrap_or("Bento")}),
                    );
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
    let Ok(tokens) = bento_lexer::lex(text) else {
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
        let prev = token(i.wrapping_sub(1));
        let public = prev == Some(&Pub);
        let before = i.saturating_sub(1 + usize::from(public));
        let mut owner = None;
        let mut scope = 0..end;
        let mut detail = name.clone();
        let mut ty = None;
        let kind;
        if token(before) == Some(&Declare) && name != "class"
            || matches!(prev, Some(Type | Enum | Trait))
            || source(i.wrapping_sub(1)) == Some("class")
        {
            let record = matches!(prev, Some(Type | Enum | Trait))
                || source(i.wrapping_sub(1)) == Some("class");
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
