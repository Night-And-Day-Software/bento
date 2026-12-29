use bento_ast::*;
use bento_lexer::Token;
use chumsky::{input::ValueInput, prelude::*};
fn application(mut name: Name, args: Option<Vec<Name>>) -> Name {
    if let Some(args) = args {
        name.0 = format!(
            "{}<{}>",
            name.0,
            args.into_iter().map(|x| x.0).collect::<Vec<_>>().join(",")
        );
    }
    name
}
fn parser<'a, I>(
    record_names: std::collections::HashSet<String>,
) -> impl Parser<'a, I, Program, extra::Err<Simple<'a, Token>>>
where
    I: ValueInput<'a, Token = Token, Span = Span>,
{
    use Token::*;
    let name = select! { Id(n) => n }.map_with(|n, e| (n, e.span()));
    let word = |s: &str| just(Id(s.into()));
    let sep = just(Sep).repeated();
    let borrow = just(Ref)
        .ignore_then(just(Mut).to(Mode::Exclusive).or_not())
        .map(|m| m.unwrap_or(Mode::Shared));
    let lifetime = just(At).ignore_then(name);
    let ty = choice((
        just(Int).to("int".to_owned()),
        just(Str).to("string".to_owned()),
        select! {Id(n)=>match n.as_str() {"i64"=>"int".into(),"number"=>"f64".into(),_=>n}},
    ))
    .map_with(|n, e| (n, e.span()));
    // Canonical application names also serve as the keys for concrete HIR layouts.
    let applied = recursive(|inner| {
        ty.clone()
            .then(
                inner
                    .separated_by(just(Comma))
                    .at_least(1)
                    .collect::<Vec<Name>>()
                    .delimited_by(just(Less), just(Greater))
                    .or_not(),
            )
            .map(|(n, args)| application(n, args))
    })
    .boxed();
    let type_args = applied
        .clone()
        .separated_by(just(Comma))
        .at_least(1)
        .collect::<Vec<_>>()
        .delimited_by(just(Less), just(Greater))
        .boxed();
    let applied_name = name
        .then(type_args)
        .map(|(n, a)| application(n, Some(a)))
        .boxed();
    let arguments = lifetime
        .clone()
        .map(Ok)
        .or(applied.map(Err))
        .separated_by(just(Comma))
        .at_least(1)
        .collect::<Vec<_>>()
        .delimited_by(just(Less), just(Greater))
        .or_not()
        .boxed();
    let annotation = just(Colon)
        .ignore_then(borrow.clone().then(lifetime.clone().or_not()).or_not())
        .then(ty.clone())
        .then(arguments)
        .map(|((spec, name), arguments)| {
            let (mode, lifetime) = spec.unwrap_or((Mode::Owned, None));
            let mut args = vec![];
            let mut types = vec![];
            for arg in arguments.unwrap_or_default() {
                match arg {
                    Ok(l) => args.push(l),
                    Err(t) => types.push(t),
                }
            }
            Annotation {
                args,
                name: application(name, (!types.is_empty()).then_some(types)),
                mode,
                lifetime,
            }
        })
        .boxed();
    let place = name
        .or(just(ResultValue).map_with(|_, e| ("result".into(), e.span())))
        .then(
            just(Dot)
                .ignore_then(name)
                .filter(|(s, _)| s != "clone")
                .repeated()
                .collect::<Vec<_>>(),
        )
        .map(|((mut n, span), parts)| {
            for (part, _) in parts {
                n.push('.');
                n.push_str(&part);
            }
            (n, span)
        })
        .boxed();
    let qualified = applied_name
        .clone()
        .then_ignore(just(Dot))
        .then(name)
        .map(|((base, s), (member, _))| (format!("{base}.{member}"), s))
        .boxed();
    let callable = qualified
        .clone()
        .or(applied_name.clone())
        .or(place.clone())
        .boxed();
    let expr = recursive(|expr| {
        let fields = name
            .then_ignore(just(Colon))
            .then(expr.clone())
            .separated_by(sep.clone().at_least(1).ignored().or(just(Comma).ignored()))
            .allow_leading()
            .allow_trailing()
            .at_least(1)
            .collect()
            .delimited_by(just(Begin), just(End));
        let args = expr
            .clone()
            .separated_by(just(Comma))
            .collect::<Vec<_>>()
            .delimited_by(just(Open), just(Close));
        let text = select! {Text(s)=>Expr::String(s)};
        let atom = choice((
            borrow
                .clone()
                .then(place.clone())
                .map(|(m, n)| Expr::Borrow(n, m)),
            just(Move).ignore_then(place.clone()).map(Expr::Move),
            just(Str)
                .then(just(Dot))
                .then(word("new"))
                .ignore_then(text.delimited_by(just(Open), just(Close))),
            text,
            place
                .clone()
                .then_ignore(
                    just(Dot)
                        .then(word("clone"))
                        .then(just(Open))
                        .then(just(Close)),
                )
                .map(Expr::Clone),
            just(True).to(Expr::Boolean(true)),
            just(False).to(Expr::Boolean(false)),
            select! {Number(n)=>Expr::Number(n),Decimal(n)=>Expr::Decimal(n),Char(c)=>Expr::Char(c)},
            applied_name.clone().or(name.filter(move |(n, _)| n=="Self" || record_names.contains(n)))
                .then_ignore(just(Begin).then(sep.clone()).then(just(End)))
                .map(|n| Expr::Record(n, vec![])),
            applied_name.clone().or(name).then(fields).map(|(n, f)| Expr::Record(n, f)),
            callable.clone().then(args).map(|(n, a)| Expr::Call(n, a)),
            qualified.clone().or(place.clone()).map(Expr::Local),
            expr.delimited_by(just(Open), just(Close)),
        ))
        .boxed();
        let prefix = choice((
            just(Minus).to(Op::Neg),
            just(Bang).to(Op::Not),
            just(Tilde).to(Op::Invert),
        ));
        let unary = prefix.repeated()
            .foldr(atom, |op, a| Expr::Unary(op, Box::new(a)))
            .boxed();
        let mut level = unary
            .foldl(just(As).ignore_then(ty).repeated(), |a, t| Expr::Cast(Box::new(a), t))
            .boxed();
        // Build left-associative levels from tightest to loosest.
        for operators in [
            vec![(Star, Op::Mul), (Slash, Op::Div), (Percent, Op::Rem)],
            vec![(Plus, Op::Add), (Minus, Op::Sub)],
            vec![(Shl, Op::Shl), (Shr, Op::Shr)],
            vec![(Amp, Op::BitAnd)],
            vec![(Caret, Op::Xor)],
            vec![(Pipe, Op::BitOr)],
            vec![
                (Equal, Op::Eq), (NotEqual, Op::Ne), (Less, Op::Lt),
                (Greater, Op::Gt), (Le, Op::Le), (Ge, Op::Ge),
            ],
            vec![(And, Op::And)],
            vec![(Or, Op::Or)],
        ] {
            let shift = operators.iter().any(|(t,_)| *t==Shr);
            let compare = operators.iter().any(|(t,_)| *t==Ge);
            let op = any().try_map(move |token, span| {
                operators.iter().find(|(t, _)| *t == token)
                    .map(|x| x.1)
                    .ok_or_else(|| Simple::new(Some(token.into()), span))
            });
            let op = just(Greater).then(just(Greater)).to_span()
                .filter(move |s:&Span| shift && s.end-s.start==2).to(Op::Shr)
                .or(just(Greater).then(just(Assign)).to_span()
                    .filter(move |s:&Span| compare && s.end-s.start==2).to(Op::Ge))
                .or(op);
            level = level.clone()
                .foldl(op.then(level).repeated(), |a, (op, b)| {
                    Expr::Binary(op, Box::new(a), Box::new(b))
                })
                .boxed();
        }
        level
    })
    .boxed();
    let bind = just(Var)
        .to(true)
        .or(just(Const).to(false))
        .then(name)
        .then(annotation.clone().or_not())
        .then(just(Assign).ignore_then(expr.clone()).or_not())
        .map(|(((m, n), t), v)| Statement::Bind(m, n, t, v));
    let assign = place.clone()
        .then(select!{ Assign=>None,AddAssign=>Some(Op::Add),SubAssign=>Some(Op::Sub),MulAssign=>Some(Op::Mul),DivAssign=>Some(Op::Div),RemAssign=>Some(Op::Rem)})
        .then(expr.clone())
        .map(|((n, add), v)| Statement::Assign(n, add, v));
    let print = word("io")
        .then(just(Dot))
        .then(word("println"))
        .to_span()
        .then(expr.clone().delimited_by(just(Open), just(Close)))
        .map(|(s, v)| Statement::Print(s, v));
    let ret = just(Return)
        .to_span()
        .then(expr.clone().or_not())
        .map(|(s, v)| Statement::Return(s, v));
    let call = callable
        .clone()
        .then(
            expr.clone()
                .separated_by(just(Comma))
                .collect()
                .delimited_by(just(Open), just(Close)),
        )
        .map(|(n, args)| Statement::Call(n, args));
    let simple = choice((bind, assign, print, ret, call)).boxed();
    let body =
        recursive(|block| {
            let pattern = qualified.or(place.clone()).then(
                name.separated_by(just(Comma))
                    .collect::<Vec<_>>()
                    .delimited_by(just(Open), just(Close))
                    .or_not(),
            );
            let arm = just(Case).ignore_then(pattern).then(block.clone()).map(
                |((variant, args), body)| Arm {
                    variant,
                    bindings: args.unwrap_or_default(),
                    body,
                },
            );
            let matching = just(Match)
                .to_span()
                .then(expr.clone())
                .then(
                    arm.separated_by(sep.clone().at_least(1))
                        .allow_leading()
                        .allow_trailing()
                        .collect()
                        .delimited_by(just(Begin), just(End)),
                )
                .map(|((span, value), arms)| Statement::Match(span, value, arms))
                .boxed();
            let conditions = expr
                .clone()
                .map_with(|e, extra| (e, extra.span()))
                .separated_by(sep.clone().at_least(1))
                .at_least(1)
                .allow_leading()
                .allow_trailing()
                .collect::<Vec<_>>()
                .delimited_by(just(Begin), just(End));
            let proof = just(Proof)
                .to_span()
                .then(conditions)
                .then_ignore(sep.clone())
                .then_ignore(just(Incorrect))
                .then(block.clone())
                .map(|((s, c), handler)| Statement::Proof(s, c, handler))
                .boxed();
            let branch = just(If)
                .ignore_then(expr.clone())
                .then(block.clone())
                .then(
                    sep.clone()
                        .ignore_then(just(Else))
                        .ignore_then(block.clone())
                        .or_not(),
                )
                .map(|((c, t), e)| Statement::If(c, t, e.unwrap_or_default()));
            let repeat = just(While)
                .ignore_then(expr.clone())
                .map(Some)
                .or(just(Loop).to(None))
                .then(block.clone())
                .map(|(c, b)| Statement::While(c, b));
            let range = just(For)
                .ignore_then(name)
                .then_ignore(just(In))
                .then(expr.clone())
                .then(just(Range).to(false).or(just(Inclusive).to(true)))
                .then(expr.clone())
                .then(block.clone())
                .map(|((((n, a), inc), b), body)| Statement::For(n, a, b, inc, body));
            let jump = just(Break)
                .to(true)
                .or(just(Continue).to(false))
                .map_with(|b, e| Statement::Jump(e.span(), b));
            choice((
                simple,
                proof,
                matching,
                branch,
                repeat,
                range,
                jump,
                block.map(Statement::Block),
            ))
            .separated_by(sep.clone().at_least(1))
            .allow_leading()
            .allow_trailing()
            .collect::<Vec<_>>()
            .delimited_by(just(Begin), just(End))
        });
    let param = name.then(annotation.clone());
    let params = param
        .clone()
        .separated_by(just(Comma))
        .collect()
        .delimited_by(just(Open), just(Close));
    let parameters = lifetime
        .clone()
        .then(just(Colon).ignore_then(lifetime).or_not())
        .map(Ok)
        .or(name.then(just(Colon).ignore_then(name).or_not()).map(Err))
        .separated_by(just(Comma))
        .at_least(1)
        .collect::<Vec<_>>()
        .delimited_by(just(Less), just(Greater))
        .or_not()
        .map(|args| {
            let mut lifetimes = vec![];
            let mut types = vec![];
            for arg in args.unwrap_or_default() {
                match arg {
                    Ok(l) => lifetimes.push(l),
                    Err(t) => types.push(t),
                }
            }
            (lifetimes, types)
        })
        .boxed();
    let record_parameters = parameters
        .clone()
        .filter(|(lt, _)| lt.iter().all(|(_, bound)| bound.is_none()));
    let signature = name
        .then(parameters.clone())
        .then(params)
        .then(annotation.or_not())
        .map(|(((name, (lt, generics)), params), result)| {
            let special = result
                .as_ref()
                .filter(|t| t.mode == Mode::Owned && t.args.is_empty())
                .map(|t| t.name.0.as_str());
            let never = special == Some("never");
            let result = if never || special == Some("void") {
                None
            } else {
                result
            };
            Function {
                generics,
                never,
                public: false,
                owner: None,
                bounds: lt
                    .iter()
                    .filter_map(|(a, b)| Some((a.clone(), b.clone()?)))
                    .collect(),
                name,
                lifetimes: lt.into_iter().map(|x| x.0).collect(),
                params,
                result,
                body: vec![],
            }
        })
        .boxed();
    let function = signature
        .clone()
        .then(body)
        .map(|(mut f, b)| {
            f.body = b;
            f
        })
        .boxed();
    let trait_decl = just(Token::Trait)
        .ignore_then(name)
        .then(
            just(Declare)
                .ignore_then(signature)
                .separated_by(sep.clone().at_least(1))
                .allow_leading()
                .allow_trailing()
                .at_least(1)
                .collect::<Vec<_>>()
                .delimited_by(just(Begin), just(End)),
        )
        .map(|(name, methods)| bento_ast::Trait { name, methods })
        .boxed();
    let field = just(Pub)
        .or_not()
        .then(param.clone())
        .then(just(Assign).ignore_then(expr).or_not())
        .map(Ok);
    let method = just(Declare)
        .ignore_then(just(Pub).or_not())
        .then(function.clone())
        .map(|(vis, mut f)| {
            f.public = vis.is_some();
            Err(Box::new(f))
        });
    let members = field
        .or(method)
        .separated_by(sep.clone().at_least(1))
        .allow_leading()
        .allow_trailing()
        .collect::<Vec<_>>()
        .delimited_by(just(Begin), just(End))
        .boxed();
    let record = just(Type)
        .to(false)
        .or(word("class").to(true))
        .then(name)
        .then(record_parameters.clone())
        .then(
            just(Colon)
                .ignore_then(
                    name.separated_by(just(Comma))
                        .at_least(1)
                        .collect::<Vec<_>>(),
                )
                .or_not(),
        )
        .then(members)
        .map(|((((class, name), (lt, generics)), implements), members)| {
            let mut r = Record {
                generics,
                implements: implements.unwrap_or_default(),
                variants: vec![],
                class,
                name,
                fields: vec![],

                lifetimes: lt.into_iter().map(|x| x.0).collect(),
                destructor: None,
            };
            let mut methods = vec![];
            for member in members {
                match member {
                    Ok(((vis, field), default)) => {
                        r.fields.push(Field {
                            name: field.0,
                            annotation: field.1,
                            public: vis.is_some() || !class,
                            default,
                        });
                    }
                    Err(f) => methods.push(*f),
                }
            }
            // Even a fieldless class needs a place for loans and drop state.
            if class && r.fields.is_empty() {
                let span = r.name.1;
                r.fields.push(Field {
                    name: ("$unit".into(), span),
                    annotation: Annotation {
                        name: ("boolean".into(), span),
                        mode: Mode::Owned,
                        lifetime: None,
                        args: vec![],
                    },
                    public: false,
                    default: Some(Expr::Boolean(false)),
                });
            }
            (r, methods)
        })
        .boxed();
    let variant = name.then(
        param
            .separated_by(just(Comma))
            .at_least(1)
            .collect::<Vec<_>>()
            .delimited_by(just(Open), just(Close))
            .or_not(),
    );
    let enumeration = just(Enum)
        .ignore_then(name)
        .then(record_parameters)
        .then(
            variant
                .separated_by(sep.clone().at_least(1))
                .at_least(1)
                .allow_leading()
                .allow_trailing()
                .collect::<Vec<_>>()
                .delimited_by(just(Begin), just(End)),
        )
        .map(|((name, (lt, generics)), items)| {
            let span = name.1;
            let mut fields = vec![Field {
                name: ("$tag".into(), span),
                annotation: Annotation {
                    name: ("int".into(), span),
                    mode: Mode::Owned,
                    lifetime: None,
                    args: vec![],
                },
                public: true,
                default: None,
            }];
            let mut variants = vec![];
            for (name, args) in items {
                let start = fields.len();
                for (arg, annotation) in args.unwrap_or_default() {
                    fields.push(Field {
                        name: (format!("${}${}", name.0, arg.0), arg.1),
                        annotation,
                        public: true,
                        default: None,
                    });
                }
                variants.push(Variant {
                    name,
                    fields: start..fields.len(),
                });
            }
            (
                Record {
                    name,
                    variants,
                    fields,
                    class: false,
                    generics,
                    implements: vec![],
                    lifetimes: lt.into_iter().map(|x| x.0).collect(),
                    destructor: None,
                },
                vec![],
            )
        })
        .boxed();
    let item = just(Declare).then(just(Pub).or_not()).ignore_then(
        trait_decl
            .map(Err)
            .or(record.or(enumeration).map(Ok).or(function.map(Err)).map(Ok)),
    );
    let import = just(Bake)
        .ignore_then(
            word("std")
                .then(just(Dot))
                .then(word("io"))
                .delimited_by(just(Open), just(Close)),
        )
        .then_ignore(sep.clone().at_least(1));
    sep.ignore_then(import.or_not())
        .then(
            item.separated_by(just(Sep).repeated().at_least(1))
                .allow_trailing()
                .collect::<Vec<_>>(),
        )
        .map(|(import, items)| {
            let mut p = Program {
                traits: vec![],
                io: import.is_some(),
                functions: vec![],
                records: vec![],
            };
            for item in items {
                let item = match item {
                    Ok(i) => i,
                    Err(t) => {
                        p.traits.push(t);
                        continue;
                    }
                };
                match item {
                    Ok((mut r, methods)) => {
                        for mut f in methods {
                            if f.name.0 == "drop" {
                                r.destructor = Some(p.functions.len());
                            }
                            f.owner = Some(r.name.0.clone());
                            f.name.0 = format!("{}.{}", r.name.0, f.name.0);
                            for t in f
                                .params
                                .iter_mut()
                                .map(|(_, t)| t)
                                .chain(f.result.iter_mut())
                            {
                                if t.name.0 == "Self" && r.generics.is_empty() {
                                    t.name.0 = r.name.0.clone();
                                }
                            }
                            p.functions.push(f);
                        }
                        p.records.push(r)
                    }
                    Err(f) => p.functions.push(f),
                }
            }
            p
        })
}

pub fn parse(source: &str) -> Result<Program, Error> {
    // A closing angle can touch another closing angle or an assignment.
    // Reassemble adjacent operator tokens only in expression position.
    let mut tokens = vec![];
    for (token, span) in bento_lexer::lex(source)? {
        if matches!(token, Token::Shr | Token::Ge) {
            tokens.push((Token::Greater, (span.start..span.start + 1).into()));
            tokens.push((
                if token == Token::Shr {
                    Token::Greater
                } else {
                    Token::Assign
                },
                (span.start + 1..span.end).into(),
            ));
        } else {
            tokens.push((token, span));
        }
    }
    let eof = (source.len()..source.len()).into();
    // Distinguish an empty initializer from an empty block after a condition.
    let record_names = tokens
        .windows(2)
        .filter_map(|pair| {
            let (Token::Id(name), _) = &pair[1] else {
                return None;
            };
            match &pair[0].0 {
                Token::Type => Some(name.clone()),
                Token::Id(keyword) if keyword == "class" => Some(name.clone()),
                _ => None,
            }
        })
        .collect();
    parser(record_names)
        .parse(tokens.as_slice().map(eof, |(t, s)| (t, s)))
        .into_result()
        .map_err(|errors| {
            let span = *errors[0].span();
            let found = source
                .get(span.start..span.end)
                .filter(|s| !s.is_empty())
                .unwrap_or("end of file");
            (span, format!("unexpected {found:?}"))
        })
}
