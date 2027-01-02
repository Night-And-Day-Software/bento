//! Closed-world dispatch. Each signature is a private enum. Named functions
//! have unit variants and lifted closures carry their concrete environment.
//! Generate the receiver body only once all targets have been seen.
use super::*;
use syntax::{Arm, Field, Function, Record, Variant};

fn annotation(ty: &str, span: Span, mode: Mode) -> Annotation {
    Annotation {
        name: (ty.into(), span),
        mode,
        lifetime: None,
        args: vec![],
    }
}

fn display(ty: &str) -> String {
    let (base, args) = parts(ty);
    if is_callable(ty)
        && let Some((result, params)) = args.split_last()
    {
        let inputs = params
            .iter()
            .map(|t| display(t))
            .collect::<Vec<_>>()
            .join(", ");
        let kind = if base == "$fn_mut" { "fn mut" } else { "fn" };
        return format!("{kind}({inputs}):{}", display(result));
    }
    ty.into()
}

fn signature(f: &Function, receiver: bool, mutable: bool, span: Span) -> Result<String> {
    let params = &f.params[usize::from(receiver)..];
    if f.never
        || f.foreign.is_some()
        || params.iter().any(|(_, t)| t.mode != Mode::Owned)
        || f.result.as_ref().is_some_and(|t| t.mode != Mode::Owned)
    {
        return Err((
            span,
            "fn requires owned parameters and an owned or void result".into(),
        ));
    }
    let mut args: Vec<_> = params.iter().map(|(_, t)| t.name.0.clone()).collect();
    args.push(
        f.result
            .as_ref()
            .map_or("void".into(), |t| t.name.0.clone()),
    );
    Ok(apply(if mutable { "$fn_mut" } else { "$fn" }, &args))
}

impl Expansion<'_> {
    pub(super) fn declare_callable(&mut self, name: &str, span: Span) -> Result<()> {
        let (base, types) = parts(name);
        let mode = if base == "$fn_mut" {
            Mode::Exclusive
        } else {
            Mode::Shared
        };
        let (&result, params) = types.split_last().expect("fn includes a result");
        self.out.records.push(Record {
            name: (name.into(), span),
            fields: vec![Field {
                name: ("$tag".into(), span),
                annotation: annotation("int", span, Mode::Owned),
                public: true,
                default: None,
            }],
            generics: vec![],
            trait_blocks: vec![],
            implements: vec![],
            variants: vec![],
            class: false,
            lifetimes: vec![],
            move_only: false,
            destructor: None,
        });
        let mut args = vec![(("self".into(), span), annotation(name, span, mode))];
        for (i, ty) in params.iter().enumerate() {
            args.push((
                (format!("$arg{i}"), span),
                annotation(ty, span, Mode::Owned),
            ));
        }
        let id = self.enqueue(
            Function {
                name: (format!("{name}.call"), span),
                owner: Some(name.into()),
                params: args,
                result: (result != "void").then(|| annotation(result, span, Mode::Owned)),
                public: true,
                foreign: None,
                hybrid_conditions: vec![],
                test: None,
                generics: vec![],
                never: false,
                lifetimes: vec![],
                bounds: vec![],
                body: vec![],
            },
            Types::new(),
        )?;
        self.dispatch.insert(name.into(), (id, vec![]));
        Ok(())
    }

    pub(super) fn check_callable(
        &self,
        key: &str,
        s: Span,
        environment: bool,
        hint: Option<&str>,
    ) -> Result<String> {
        let f = self
            .out
            .functions
            .iter()
            .find(|f| f.name.0 == key)
            .ok_or((s, "unknown callable".to_owned()))?;
        let mutable = hint.is_some_and(|h| h.starts_with("$fn_mut<"));
        if environment && !mutable && f.params[0].1.mode != Mode::Shared {
            return Err((s, "mutable closure cannot be used as fn".into()));
        }
        let ty = signature(f, environment, mutable, s)?;
        if let Some(expected) = hint.filter(|h| is_callable(h))
            && expected != ty
        {
            return Err((
                s,
                format!(
                    "function signature mismatch: expected {}, found {}",
                    display(expected),
                    display(&ty)
                ),
            ));
        }
        Ok(ty)
    }

    pub(super) fn wrap(
        &mut self,
        e: &mut Expr,
        (key, s): Name,
        environment: bool,
        hint: Option<&str>,
    ) -> Result<String> {
        let ty = self.check_callable(&key, s, environment, hint)?;
        self.ensure(&ty, s)?;
        let (_, targets) = self.dispatch.get_mut(&ty).unwrap();
        let r = self
            .out
            .records
            .iter_mut()
            .find(|r| r.name.0 == ty)
            .unwrap();
        let index = targets.iter().position(|k| k == &key).unwrap_or_else(|| {
            let index = targets.len();
            let start = r.fields.len();
            if environment {
                r.fields.push(Field {
                    name: (format!("$env{index}"), s),
                    annotation: annotation(key.strip_suffix(".call").unwrap(), s, Mode::Owned),
                    public: true,
                    default: None,
                });
            }
            r.variants.push(Variant {
                name: (format!("$target{index}"), s),
                fields: start..r.fields.len(),
            });
            targets.push(key);
            index
        });
        let args = if environment {
            vec![std::mem::replace(e, Expr::Boolean(false))]
        } else {
            vec![]
        };
        *e = Expr::Call((format!("{ty}.$target{index}"), s), args);
        Ok(ty)
    }

    pub(super) fn finish_dispatch(&mut self) {
        for (ty, (id, targets)) in &self.dispatch {
            let r = self.out.records.iter().find(|r| r.name.0 == *ty).unwrap();
            let f = &mut self.out.functions[*id];
            let s = f.name.1;
            if targets.is_empty() {
                f.body.push(Statement::Call(
                    ("panic".into(), s),
                    vec![Expr::String("uninhabited function type".into())],
                ));
                continue;
            }
            let arms = r
                .variants
                .iter()
                .zip(targets)
                .map(|(variant, key)| {
                    let mut bindings = vec![];
                    let name = if variant.fields.is_empty() {
                        key.clone()
                    } else {
                        bindings.push(("$env".into(), s));
                        "$env.call".into()
                    };
                    let args = f
                        .params
                        .iter()
                        .skip(1)
                        .map(|(n, _)| Expr::Local(n.clone()))
                        .collect();
                    let action = if f.result.is_some() {
                        Statement::Return(s, Some(Expr::Call((name, s), args)))
                    } else {
                        Statement::Call((name, s), args)
                    };
                    Arm {
                        variant: variant.name.clone(),
                        bindings,
                        body: vec![action],
                    }
                })
                .collect();
            f.body
                .push(Statement::Match(s, Expr::Local(("self".into(), s)), arms));
        }
    }
}
