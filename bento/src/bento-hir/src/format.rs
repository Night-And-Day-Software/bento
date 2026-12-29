use super::*;
use syntax::Format;

// Substitute positional fields before specialization and ? lowering, so all
// operands follow the usual left-to-right evaluation and cleanup rules.
pub(super) fn expand(name: &Name, args: &mut Vec<Expr>) -> Result<Expr> {
    let mut args = std::mem::take(args).into_iter();
    if name.0 == "#to_string" {
        let (Some(value), None) = (args.next(), args.next()) else {
            return Err((name.1, "fmt.to_string expects one value".into()));
        };
        return Ok(Expr::Call(
            ("#render".into(), name.1),
            vec![value, Expr::String(String::new())],
        ));
    }
    let Some(mut template) = args.next() else {
        return Err((name.1, "fmt.format expects a string literal".into()));
    };
    match &mut template {
        Expr::Call((key, _), parts) if key == "#interpolate" => {
            for part in parts {
                if let Expr::Call((key, span), field) = part
                    && key == "#render"
                    && field.len() == 1
                {
                    let value = args
                        .next()
                        .ok_or_else(|| (*span, "missing argument for format field".into()))?;
                    field.insert(0, value);
                }
            }
        }
        Expr::String(_) => {}
        _ => return Err((name.1, "fmt.format expects a string literal".into())),
    }
    if args.next().is_some() {
        return Err((name.1, "unused format argument".into()));
    }
    Ok(template)
}

fn parse(spec: &str, span: Span) -> Result<Format> {
    let bad = || (span, format!("invalid format specifier '{spec}'"));
    let (digits, style) = match spec.as_bytes().last() {
        Some(&c @ (b'x' | b'X' | b'b' | b'o' | b'd' | b'f' | b'e' | b'E')) => {
            (&spec[..spec.len() - 1], c)
        }
        _ => (spec, 0),
    };
    let (width, precision) = if let Some((w, p)) = digits.split_once('.') {
        if !p.bytes().all(|c| c.is_ascii_digit()) {
            return Err(bad());
        }
        (
            w,
            Some(p.parse::<u8>().ok().filter(|&p| p <= 64).ok_or_else(bad)?),
        )
    } else {
        (digits, None)
    };
    if !width.bytes().all(|c| c.is_ascii_digit()) {
        return Err(bad());
    }
    let zero = width.starts_with('0');
    let width = if width.is_empty() {
        0
    } else {
        width
            .parse::<u16>()
            .ok()
            .filter(|&w| w <= 4096)
            .ok_or_else(bad)?
    };
    Ok(Format {
        width,
        precision,
        zero,
        style,
    })
}

impl Scope<'_> {
    pub(super) fn render(&self, n: &Name, args: &[Expr]) -> Result<Value> {
        if n.0 == "#interpolate" {
            let values = args
                .iter()
                .map(|arg| self.scalar(arg, n.1).map(|(_, v)| v))
                .collect::<Result<_>>()?;
            return Ok(Value::JoinStrings(values));
        }
        let [expr, Expr::String(spec)] = args else {
            return Err((n.1, "empty interpolation field requires fmt.format".into()));
        };
        let fmt = parse(spec, n.1)?;
        // Reading a named string should never move it out of its owner.
        let (ty, v) = if let Expr::Local(place) = expr
            && self.place(place)?.0 == "string"
        {
            (Ty::String, Value::Clone(self.local(place)?, place.1))
        } else {
            self.scalar(expr, n.1)?
        };
        if !fmt.accepts(ty) {
            return Err((
                n.1,
                format!("format specifier '{spec}' is invalid for {}", ty.name()),
            ));
        }
        if ty == Ty::String && fmt.width == 0 {
            return Ok(v);
        }
        Ok(Value::Format(ty, fmt, Box::new(v)))
    }
}
