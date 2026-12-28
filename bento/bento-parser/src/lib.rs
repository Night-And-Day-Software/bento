use bento_ast::*;
use bento_lexer::Token;
use chumsky::{input::ValueInput, prelude::*};
fn parser<'a, I>() -> impl Parser<'a, I, Program, extra::Err<Simple<'a, Token>>>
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
        select! {Id(n)=>n},
    ))
    .map_with(|n, e| (n, e.span()));
    let arguments = lifetime
        .clone()
        .separated_by(just(Comma))
        .at_least(1)
        .collect::<Vec<_>>()
        .delimited_by(just(Less), just(Greater))
        .or_not()
        .boxed();
    let annotation = just(Colon)
        .ignore_then(borrow.clone().then(lifetime.clone().or_not()).or_not())
        .then(ty)
        .then(arguments.clone())
        .map(|((spec, name), args)| {
            let (mode, lifetime) = spec.unwrap_or((Mode::Owned, None));
            Annotation {
                args: args.unwrap_or_default(),
                name,
                mode,
                lifetime,
            }
        })
        .boxed();
    let place = name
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
            select! {Number(n)=>Expr::Number(n)},
            name.then(fields).map(|(n, f)| Expr::Record(n, f)),
            name.then(args).map(|(n, a)| Expr::Call(n, a)),
            place.clone().map(Expr::Local),
            expr.delimited_by(just(Open), just(Close)),
        ))
        .boxed();
        let sum = atom
            .clone()
            .foldl(just(Plus).ignore_then(atom).repeated(), |a, b| {
                Expr::Add(Box::new(a), Box::new(b))
            })
            .boxed();
        let cmp = choice((
            just(Equal).to(Comparison::Eq),
            just(NotEqual).to(Comparison::Ne),
            just(Less).to(Comparison::Lt),
            just(Greater).to(Comparison::Gt),
            just(Le).to(Comparison::Le),
            just(Ge).to(Comparison::Ge),
        ));
        sum.clone()
            .then(cmp.then(sum).or_not())
            .map(|(a, tail)| match tail {
                Some((op, b)) => Expr::Compare(op, Box::new(a), Box::new(b)),
                None => a,
            })
    })
    .boxed();
    let bind = just(Var)
        .to(true)
        .or(just(Const).to(false))
        .then(name)
        .then(annotation.clone().or_not())
        .then(just(Assign).ignore_then(expr.clone()).or_not())
        .map(|(((m, n), t), v)| Statement::Bind(m, n, t, v));
    let assign = place
        .then(just(AddAssign).to(true).or(just(Assign).to(false)))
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
    let call = name
        .then(
            expr.clone()
                .separated_by(just(Comma))
                .collect()
                .delimited_by(just(Open), just(Close)),
        )
        .map(|(n, args)| Statement::Call(n, args));
    let simple = choice((bind, assign, print, ret, call)).boxed();
    let body = recursive(|block| {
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
    let lifetimes = lifetime
        .clone()
        .then(just(Colon).ignore_then(lifetime).or_not())
        .separated_by(just(Comma))
        .at_least(1)
        .collect::<Vec<_>>()
        .delimited_by(just(Less), just(Greater))
        .or_not();
    let function = name
        .then(lifetimes)
        .then(params)
        .then(annotation.or_not())
        .then(body.clone())
        .map(|((((name, lt), params), result), body)| {
            let lt = lt.unwrap_or_default();
            Function {
                bounds: lt
                    .iter()
                    .filter_map(|(a, b)| Some((a.clone(), b.clone()?)))
                    .collect(),
                name,
                lifetimes: lt.into_iter().map(|x| x.0).collect(),
                params,
                result,
                body,
            }
        })
        .boxed();
    let drop_body = just(Declare)
        .ignore_then(word("drop"))
        .then_ignore(just(Open))
        .then_ignore(word("self"))
        .then_ignore(just(Colon))
        .then_ignore(just(Ref))
        .then_ignore(just(Mut))
        .then_ignore(word("Self"))
        .then_ignore(just(Close))
        .ignore_then(body)
        .boxed();
    let fields = just(Pub)
        .or_not()
        .ignore_then(param)
        .separated_by(sep.clone().at_least(1))
        .at_least(1)
        .allow_leading()
        .collect::<Vec<_>>()
        .boxed();
    let record = just(Type)
        .to(false)
        .or(word("class").to(true))
        .then(name)
        .then(arguments)
        .then_ignore(just(Begin))
        .then(fields)
        .then(sep.clone().at_least(1).ignore_then(drop_body).or_not())
        .then_ignore(sep.clone())
        .then_ignore(just(End))
        .filter(|((((class, _), _), _), drop)| *class || drop.is_none())
        .map(|((((_, name), lt), fields), drop)| {
            (
                Record {
                    name,
                    fields,
                    lifetimes: lt.unwrap_or_default(),
                    destructor: None,
                },
                drop,
            )
        })
        .boxed();
    let item = just(Declare)
        .then(just(Pub).or_not())
        .ignore_then(record.map(Ok).or(function.map(Err)));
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
                io: import.is_some(),
                functions: vec![],
                records: vec![],
            };
            for item in items {
                match item {
                    Ok((mut r, drop)) => {
                        if let Some(body) = drop {
                            let span = r.name.1;
                            r.destructor = Some(p.functions.len());
                            p.functions.push(Function {
                                name: (format!("$drop_{}", r.name.0), span),
                                lifetimes: vec![],
                                bounds: vec![],
                                params: vec![(
                                    ("self".into(), span),
                                    Annotation {
                                        name: r.name.clone(),
                                        mode: Mode::Exclusive,
                                        lifetime: None,
                                        args: vec![],
                                    },
                                )],
                                result: None,
                                body,
                            });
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
    let tokens = bento_lexer::lex(source)?;
    let eof = (source.len()..source.len()).into();
    parser()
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
