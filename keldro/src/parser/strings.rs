//! Expand string fields into internal calls before parsing. The ordinary
//! expression grammar then handles operators, calls, indexing and propagation.
use super::*;
type Tokens = Vec<(Token, Span)>;

pub fn tokenize(source: &str, offset: usize, depth: usize) -> Result<Tokens, Error> {
    let shift = |s: Span| Span::from(s.start + offset..s.end + offset);
    if depth > 32 {
        return Err((
            shift((0..source.len()).into()),
            "string interpolation nesting limit exceeded".into(),
        ));
    }
    let mut out = vec![];
    for (token, span) in crate::lexer::lex(source).map_err(|(s, m)| (shift(s), m))? {
        let span = shift(span);
        if let Token::Text(raw) = &token
            && raw.contains(['{', '}', '\\'])
        {
            // Import paths and test labels are metadata, not expressions.
            let metadata = matches!(out.last(),Some((Token::Id(n),_)) if n=="test" || n=="c")
                || matches!(out.as_slice(), [.., (Token::Bake, _), (Token::Open, _)]);
            expand(raw, span, depth, metadata, &mut out)?;
        } else {
            out.push((token, span));
        }
    }
    Ok(out)
}

fn expand(
    raw: &str,
    span: Span,
    depth: usize,
    metadata: bool,
    out: &mut Tokens,
) -> Result<(), Error> {
    use Token::*;
    let at = |a, b| Span::from(span.start + 1 + a..span.start + 1 + b);
    let mut chars = raw.char_indices().peekable();
    let mut text = String::new();
    let mut fields = vec![];
    let mut start = 0;
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => text.push(match chars.next().map(|x| x.1) {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some(c @ ('"' | '\\' | '{' | '}')) => c,
                _ => return Err((at(i, i + 1), "invalid string escape".into())),
            }),
            '{' | '}' if metadata => text.push(c),
            '{' | '}' if chars.next_if(|&(_, next)| next == c).is_some() => text.push(c),
            '}' => {
                return Err((
                    at(i, i + 1),
                    "unmatched '}' in string, use '}}' for a literal brace".into(),
                ));
            }
            '{' => {
                if !text.is_empty() {
                    fields.push(vec![(Text(std::mem::take(&mut text)), at(start, i))]);
                }
                let mut nesting = vec![];
                let mut colon = None;
                let mut quote = None;
                let end = loop {
                    let Some((j, ch)) = chars.next() else {
                        return Err((at(i, i + 1), "unclosed interpolation field".into()));
                    };
                    if let Some(q) = quote {
                        if ch == '\\' {
                            chars.next();
                        } else if ch == q {
                            quote = None;
                        }
                        continue;
                    }
                    match ch {
                        '"' | '\'' => quote = Some(ch),
                        '(' => nesting.push(')'),
                        '[' => nesting.push(']'),
                        '{' => nesting.push('}'),
                        '}' if nesting.is_empty() => break j,
                        ')' | ']' | '}' => {
                            if nesting.pop() != Some(ch) {
                                return Err((
                                    at(j, j + 1),
                                    "mismatched interpolation delimiter".into(),
                                ));
                            }
                        }
                        ':' if nesting.is_empty() && colon.is_none() => colon = Some(j),
                        ',' | ';' if nesting.is_empty() => {
                            return Err((
                                at(j, j + 1),
                                "expected one interpolation expression".into(),
                            ));
                        }
                        _ => {}
                    }
                };
                let expr = &raw[i + 1..colon.unwrap_or(end)];
                let spec = colon.map_or("", |j| &raw[j + 1..end]);
                let site = at(i, end + 1);
                let mut field = vec![(Id("#render".into()), at(i, i + 1)), (Open, at(i, i + 1))];
                if !expr.trim().is_empty() {
                    field.extend(tokenize(expr, site.start + 1, depth + 1)?);
                    field.push((Comma, at(end, end)));
                }
                field.push((Text(spec.into()), at(colon.unwrap_or(end), end)));
                field.push((Close, at(end, end + 1)));
                fields.push(field);
                start = end + 1;
            }
            _ => text.push(c),
        }
    }
    if fields.is_empty() {
        out.push((Text(text), span));
        return Ok(());
    }
    let open = Span::from(span.start..span.start + 1);
    out.extend([(Id("#interpolate".into()), open), (Open, open)]);
    if !text.is_empty() {
        fields.push(vec![(Text(text), at(start, raw.len()))]);
    }
    for (i, field) in fields.into_iter().enumerate() {
        if i > 0 {
            let pos = field[0].1.start;
            out.push((Comma, (pos..pos).into()));
        }
        out.extend(field);
    }
    out.push((Close, (span.end - 1..span.end).into()));
    Ok(())
}
