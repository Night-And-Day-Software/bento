mod closures;
mod strings;
use crate::ast::*;
use crate::lexer::Token;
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
pub struct Import {
    pub path: String,
    pub literal: bool,
    pub alias: Option<Name>,
    pub members: Vec<(Name, Option<Name>)>,
    pub span: Span,
}

pub struct Test {
    pub label: Option<String>,
    pub span: Span,
    pub body: Vec<Statement>,
}

pub struct Module {
    pub tests: Vec<Test>,
    pub imports: Vec<Import>,
    pub exports: Vec<Name>,
    pub program: Program,
}

fn aggregate(base: String, items: Vec<Expr>, span: Span) -> Expr {
    let fields = items
        .into_iter()
        .enumerate()
        .map(|(i, e)| {
            let field = if base == "$tuple" {
                i.to_string()
            } else {
                format!("${i}")
            };
            ((field, span), e)
        })
        .collect();
    Expr::Record((base, span), fields)
}

fn indexed(e: Expr, indices: Vec<Expr>) -> Expr {
    if indices.is_empty() {
        e
    } else {
        Expr::Indexed(Box::new(e), indices)
    }
}

// Static projections are ordinary places. Each # in a path stands for the
// next runtime index expression, in evaluation order.
fn projection<'a, I>(
    root: impl Parser<'a, I, String, extra::Err<Simple<'a, Token>>> + Clone + 'a,
    expr: impl Parser<'a, I, Expr, extra::Err<Simple<'a, Token>>> + Clone + 'a,
) -> impl Parser<'a, I, (Name, Vec<Expr>), extra::Err<Simple<'a, Token>>> + Clone
where
    I: ValueInput<'a, Token = Token, Span = Span>,
{
    use Token::*;
    let field = just(Dot)
        .ignore_then(select! {Id(n) if n!="clone"=>n,Number(i)=>i.to_string()})
        .map(Ok);
    let subscript = expr
        .delimited_by(just(LeftBracket), just(RightBracket))
        .map(Err);
    root.then(field.or(subscript).repeated().collect::<Vec<_>>())
        .map_with(|(mut path, parts), extra| {
            let mut indices = vec![];
            for part in parts {
                path.push('.');
                match part {
                    Ok(field) => path.push_str(&field),
                    Err(Expr::Number(i)) => path.push_str(&format!("${i}")),
                    Err(e) => {
                        path.push('#');
                        indices.push(e);
                    }
                }
            }
            ((path, extra.span()), indices)
        })
        .boxed()
}

fn function_result(result: Option<Annotation>) -> (Option<Annotation>, bool) {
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
    (result, never)
}

fn parser<'a, I>(
    record_names: std::collections::HashSet<String>,
) -> impl Parser<'a, I, Result<Module, Error>, extra::Err<Simple<'a, Token>>>
where
    I: ValueInput<'a, Token = Token, Span = Span>,
{
    use Token::*;
    let name = select! { Id(n) => n }.map_with(|n, e| (n, e.span()));
    let segment = name
        .or(just(ResultValue).map_with(|_, e| ("result".to_owned(), e.span())))
        .or(just(Str).map_with(|_, e| ("string".to_owned(), e.span())));
    let path = segment
        .clone()
        .separated_by(just(Dot))
        .at_least(1)
        .collect::<Vec<_>>()
        .map_with(|parts, e| {
            (
                parts.into_iter().map(|n| n.0).collect::<Vec<_>>().join("."),
                e.span(),
            )
        })
        .boxed();
    let word = |s: &str| just(Id(s.into()));
    let sep = just(Sep).repeated();
    let borrow = just(Ref)
        .ignore_then(just(Mut).to(Mode::Exclusive).or_not())
        .map(|m| m.unwrap_or(Mode::Shared));
    let lifetime = just(At).ignore_then(name);
    let pointer = word("ptr")
        .ignore_then(just(Less))
        .ignore_then(just(Const).to("const").or(just(Mut).to("mut")));
    let scalar = just(Int)
        .to("int".to_owned())
        .or(select! {Id(n)=>n})
        .map(|n| match n.as_str() {
            "i64" => "int".into(),
            "number" => "f64".into(),
            "cstr" => "*const u8".into(),
            _ => n,
        });
    let nested = pointer
        .clone()
        .then(scalar.clone())
        .then_ignore(just(Greater))
        .map(|(mode, element)| format!("*{mode} {element}"));
    let ty = choice((
        pointer
            .then(nested.or(scalar))
            .then_ignore(just(Greater))
            .map(|(mode, element)| {
                if mode == "const" && element == "u8" {
                    "cstr".into()
                } else {
                    format!("*{mode} {element}")
                }
            }),
        just(Int).to("int".to_owned()),
        path.clone().map(|(n, _)| match n.as_str() {
            "i64" => "int".into(),
            "number" => "f64".into(),
            _ => n,
        }),
    ))
    .map_with(|n, e| (n, e.span()));
    // Canonical application names also serve as the keys for concrete HIR layouts.
    let applied = recursive(|inner| {
        let array = inner
            .clone()
            .then_ignore(just(Sep))
            .then(select! {Number(n)=>n})
            .delimited_by(just(LeftBracket), just(RightBracket))
            .map_with(|(t, n): (Name, u128), e| (format!("$array{n}<{}>", t.0), e.span()));
        let tuple = inner
            .clone()
            .then_ignore(just(Comma))
            .then(
                inner
                    .clone()
                    .separated_by(just(Comma))
                    .allow_trailing()
                    .collect::<Vec<Name>>(),
            )
            .delimited_by(just(Open), just(Close))
            .map_with(|(first, mut rest), e| {
                rest.insert(0, first);
                application(("$tuple".into(), e.span()), Some(rest))
            });
        let callable = word("fn")
            .ignore_then(just(Mut).or_not())
            .then(
                inner
                    .clone()
                    .separated_by(just(Comma))
                    .collect::<Vec<Name>>()
                    .delimited_by(just(Open), just(Close)),
            )
            .then_ignore(just(Colon))
            .then(inner.clone())
            .map_with(|((mutable, mut args), result), e| {
                args.push(result);
                let base = if mutable.is_some() { "$fn_mut" } else { "$fn" };
                application((base.into(), e.span()), Some(args))
            });
        callable.or(array).or(tuple).or(ty
            .clone()
            .then(
                inner
                    .separated_by(just(Comma))
                    .at_least(1)
                    .collect::<Vec<Name>>()
                    .delimited_by(just(Less), just(Greater))
                    .or_not(),
            )
            .map(|(n, args)| application(n, args)))
    })
    .boxed();
    let type_args = applied
        .clone()
        .separated_by(just(Comma))
        .at_least(1)
        .collect::<Vec<_>>()
        .delimited_by(just(Less), just(Greater))
        .boxed();
    let applied_name = path
        .clone()
        .then(type_args)
        .map(|(n, a)| application(n, Some(a)))
        .boxed();
    let arguments = lifetime
        .clone()
        .map(Ok)
        .or(applied.clone().map(Err))
        .separated_by(just(Comma))
        .at_least(1)
        .collect::<Vec<_>>()
        .delimited_by(just(Less), just(Greater))
        .or_not()
        .boxed();
    let annotated_type = borrow
        .clone()
        .then(lifetime.clone().or_not())
        .or_not()
        .then(
            word("fn")
                .then(just(Mut).or_not())
                .then(just(Open))
                .rewind()
                .ignore_then(applied.clone())
                .or(ty.clone())
                .or(applied),
        )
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
    let annotation = just(Colon).ignore_then(annotated_type.clone());
    let result_type = just(Arrow).or(just(Colon)).ignore_then(annotated_type);
    let visibility = just(Declare)
        .ignore_then(just(Pub).or_not())
        .or(just(Pub).then_ignore(just(Declare)).map(Some))
        .boxed();
    let qualified = applied_name
        .clone()
        .then_ignore(just(Dot))
        .then(name)
        .map(|((base, s), (member, _))| (format!("{base}.{member}"), s))
        .boxed();
    let root = segment.clone().map(|n| n.0);
    let expr = recursive(|expr| {
        let place = projection(root.clone(),expr.clone()).boxed();
        let callable = qualified.clone().or(applied_name.clone()).boxed();
        let items = expr.clone().padded_by(sep.clone()).separated_by(just(Comma)).allow_trailing().collect::<Vec<Expr>>();
        let array = items.clone().delimited_by(just(LeftBracket),just(RightBracket))
            .map_with(|items,e| aggregate(format!("$array{}",items.len()),items,e.span()));
        let tuple = expr.clone().padded_by(sep.clone()).then(just(Comma).ignore_then(items).or_not())
            .delimited_by(just(Open),just(Close))
            .map_with(|(first,rest),e| if let Some(mut rest)=rest { rest.insert(0,first); aggregate("$tuple".into(),rest,e.span()) } else {first});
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
        let atom = choice((array,tuple,
            word("c").ignore_then(select! {Text(s)=>Expr::CString(s)}),
            borrow
                .clone()
                .then(place.clone())
                .map(|(m, (n,i))| indexed(Expr::Borrow(n, m),i)),
            just(Move).ignore_then(place.clone()).map(|(n,i)|indexed(Expr::Move(n),i)),
            just(Str)
                .then(just(Dot))
                .then(word("new"))
                .ignore_then(expr.clone().filter(|e| matches!(e,Expr::String(_)) || matches!(e,Expr::Call((n,_),_) if n=="#interpolate")).delimited_by(just(Open), just(Close))),
            text,
            just(True).to(Expr::Boolean(true)),
            just(False).to(Expr::Boolean(false)),
            select! {Number(n)=>Expr::Number(n),Decimal(n)=>Expr::Decimal(n),Char(c)=>Expr::Char(c)},
            applied_name.clone().or(path.clone().filter(move |(n, _)| record_names.contains(n) || n.rsplit('.').next().is_some_and(|t|t.starts_with(char::is_uppercase))))
                .then_ignore(just(Begin).then(sep.clone()).then(just(End)))
                .map(|n| Expr::Record(n, vec![])),
            applied_name.clone().or(path.clone()).then(fields).map(|(n, f)| Expr::Record(n, f)),
            callable.then(args.clone()).map(|(n, a)| Expr::Call(n, a)),
            qualified.clone().map(Expr::Local),
            place.then(
                just(Dot).then(word("clone")).then(just(Open)).then(just(Close)).to(None)
                    .or(args.map(Some)).or_not()
            ).map(|((n,i),suffix)| indexed(match suffix {
                Some(None)=>Expr::Clone(n),
                Some(Some(a))=>Expr::Call(n,a),
                None=>Expr::Local(n)
            },i)),
        )).boxed();
        let suffix=projection(empty().to(String::new()),expr.clone()).boxed();
        let atom = atom.then(suffix).map(|(base,(path,indices))| {
            if path.0.is_empty() {base}
            else {Expr::Project(Box::new(base),path,indices)}
        }).foldl(just(Question).to_span().repeated(), |e,s| Expr::Try(Box::new(e),s)).boxed();
        let prefix = choice((
            just(Minus).to(Op::Neg),
            just(Bang).to(Op::Not),
            just(Tilde).to(Op::Invert),
        ));
        let unary = prefix.map(Some).or(just(Star).to(None))
            .map_with(|op,e|(op,e.span())).repeated()
            .foldr(atom, |(op,s), a| match op {
                Some(op)=>Expr::Unary(op, Box::new(a)),
                None=>Expr::Call(("#load".into(),s),vec![a]),
            })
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
    let closure = just(Var)
        .to(true)
        .or(just(Const).to(false))
        .then(name)
        .then(annotation.clone().or_not())
        .then_ignore(just(Assign))
        .then(
            borrow
                .clone()
                .then(name)
                .separated_by(just(Comma))
                .at_least(1)
                .collect::<Vec<_>>()
                .delimited_by(just(LeftBracket), just(RightBracket))
                .or_not(),
        )
        .then(
            name.then(annotation.clone())
                .separated_by(just(Comma))
                .collect::<Vec<_>>()
                .delimited_by(just(Open), just(Close)),
        )
        .then(result_type.clone())
        .then_ignore(just(Assign))
        .then_ignore(just(Greater))
        .boxed();
    let bind = just(Var)
        .to(true)
        .or(just(Const).to(false))
        .then(name)
        .then(annotation.clone().or_not())
        .then(just(Assign).ignore_then(expr.clone()).or_not())
        .map(|(((m, n), t), v)| Statement::Bind(m, n, t, v));
    let assign = projection(root.clone(),expr.clone())
        .then(select!{ Assign=>None,AddAssign=>Some(Op::Add),SubAssign=>Some(Op::Sub),MulAssign=>Some(Op::Mul),DivAssign=>Some(Op::Div),RemAssign=>Some(Op::Rem)})
        .then(expr.clone())
        .map(|(((n,i), add), v)| if i.is_empty(){Statement::Assign(n, add, v)} else {Statement::IndexedAssign(n,i,add,v)});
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
    let call = expr
        .clone()
        .filter(|e| {
            matches!(e, Expr::Call(..) | Expr::Try(..))
                || matches!(e,Expr::Indexed(inner,_) if matches!(**inner,Expr::Call(..)))
        })
        .map(|e| match e {
            Expr::Call(n, args) => Statement::Call(n, args),
            Expr::Indexed(..) => Statement::IndexedCall(e),
            Expr::Try(_, s) => Statement::Block(vec![Statement::Bind(
                false,
                ("$discard_try".into(), s),
                None,
                Some(e),
            )]),
            _ => unreachable!(),
        });
    let store = just(Star)
        .to_span()
        .then(expr.clone())
        .then_ignore(just(Assign))
        .then(expr.clone())
        .map(|((s, p), v)| Statement::Call(("#store".into(), s), vec![p, v]));
    let simple = choice((bind, store, assign, print, ret, call)).boxed();
    let body =
        recursive(|block| {
            let closure = closure
                .then(
                    block.clone().or(expr
                        .clone()
                        .map_with(|e, extra| vec![Statement::Return(extra.span(), Some(e))])),
                )
                .map(
                    |((((((mutable, n), signature), captures), params), result), body)| {
                        Statement::Closure(
                            mutable,
                            n,
                            signature,
                            captures.unwrap_or_default(),
                            params,
                            result,
                            body,
                        )
                    },
                )
                .boxed();
            let pattern = qualified.or(path.clone()).then(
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
            // A named cursor advances in place. Evaluate a cursor factory only once.
            let iterate = just(For)
                .ignore_then(name)
                .then_ignore(just(In))
                .then(
                    expr.clone()
                        .filter(|e| matches!(e, Expr::Call(..)))
                        .or(name.map(Expr::Local)),
                )
                .then(block.clone())
                .map(|((binding, source), body)| {
                    let span = binding.1;
                    let (cursor, init) = match source {
                        Expr::Local(n) => (n.0, None),
                        value => (format!("$iter{}", span.start), Some(value)),
                    };
                    let next = Expr::Call((format!("{cursor}.$next"), span), vec![]);
                    let repeat = Statement::While(
                        None,
                        vec![Statement::Match(
                            span,
                            next,
                            vec![
                                Arm {
                                    variant: ("Some".into(), span),
                                    bindings: vec![binding],
                                    body,
                                },
                                Arm {
                                    variant: ("None".into(), span),
                                    bindings: vec![],
                                    body: vec![Statement::Jump(span, true)],
                                },
                            ],
                        )],
                    );
                    if let Some(init) = init {
                        Statement::Block(vec![
                            Statement::Bind(true, (cursor, span), None, Some(init)),
                            repeat,
                        ])
                    } else {
                        repeat
                    }
                });
            let jump = just(Break)
                .to(true)
                .or(just(Continue).to(false))
                .map_with(|b, e| Statement::Jump(e.span(), b));
            choice((
                word("unsafe")
                    .ignore_then(block.clone())
                    .map(Statement::Unsafe),
                closure,
                simple,
                proof,
                matching,
                branch,
                repeat,
                range,
                iterate,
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
    // Lower shorthand to the same annotation used by explicit receivers.
    let receiver = borrow
        .or_not()
        .then(name.filter(|(n, _)| n == "self"))
        .map(|(mode, name)| {
            let annotation = Annotation {
                name: ("Self".into(), name.1),
                mode: mode.unwrap_or(Mode::Owned),
                lifetime: None,
                args: vec![],
            };
            (name, annotation)
        });
    let params = |method: bool| {
        param
            .clone()
            .or(receiver.clone().filter(move |_| method))
            .then(
                just(Comma)
                    .ignore_then(param.clone())
                    .repeated()
                    .collect::<Vec<_>>(),
            )
            .map(|(first, rest)| std::iter::once(first).chain(rest).collect::<Vec<_>>())
            .or(empty().to(vec![]))
            .delimited_by(just(Open), just(Close))
            .boxed()
    };
    let parameters = lifetime
        .clone()
        .then(just(Colon).ignore_then(lifetime).or_not())
        .map(Ok)
        .or(name
            .then(just(Colon).ignore_then(path.clone()).or_not())
            .map(Err))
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
    let signature = |method| {
        name.then(parameters.clone())
            .then(params(method))
            .then(result_type.clone().or_not())
            .map(|(((name, (lt, generics)), params), result)| {
                let (result, never) = function_result(result);
                Function {
                    foreign: None,
                    hybrid_conditions: vec![],
                    test: None,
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
            .boxed()
    };
    // Keep test contextual so std.test and ordinary test() functions still parse.
    let test = just(Declare)
        .ignore_then(just(Id("test".into())))
        .ignore_then(select! {Text(label) => label}.or_not())
        .then(body.clone())
        .map_with(|(label, body), e| Test {
            label,
            body,
            span: e.span(),
        });
    let function = |method| {
        signature(method)
            .then(body.clone())
            .map(|(mut f, b)| {
                f.body = b;
                f
            })
            .boxed()
    };
    let trait_decl = just(Token::Trait)
        .ignore_then(name)
        .then(
            just(Declare)
                .ignore_then(signature(true))
                .separated_by(sep.clone().at_least(1))
                .allow_leading()
                .allow_trailing()
                .at_least(1)
                .collect::<Vec<_>>()
                .delimited_by(just(Begin), just(End)),
        )
        .map(|(name, methods)| crate::ast::Trait { name, methods })
        .boxed();
    let implementation = just(Declare)
        .or_not()
        .ignore_then(word("impl"))
        .ignore_then(record_parameters.clone())
        .then(path.clone().then_ignore(just(For)).or_not())
        .then(name.then(record_parameters.clone()))
        .then(
            visibility
                .clone()
                .then(function(true))
                .map(|(vis, mut f)| {
                    f.public = vis.is_some();
                    f
                })
                .separated_by(sep.clone().at_least(1))
                .allow_leading()
                .allow_trailing()
                .collect::<Vec<_>>()
                .delimited_by(just(Begin), just(End)),
        )
        .boxed();
    let field = just(Pub)
        .or_not()
        .then(param.clone())
        .then(just(Assign).ignore_then(expr).or_not())
        .map(Ok);
    let method = visibility.clone().then(function(true)).map(|(vis, mut f)| {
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
        .to((false, false))
        .or(word("class").to((true, false)))
        .or(word("struct").to((true, true)))
        .then(name)
        .then(record_parameters.clone())
        .then(
            just(Colon)
                .ignore_then(
                    path.clone()
                        .separated_by(just(Comma))
                        .at_least(1)
                        .collect::<Vec<_>>(),
                )
                .or_not(),
        )
        .then(members)
        .filter(|(((((_, structure), _), _), implements), members)| {
            !structure || (implements.is_none() && members.iter().all(Result::is_ok))
        })
        .map(
            |(((((class, _), name), (lt, generics)), implements), members)| {
                let mut r = Record {
                    generics,
                    trait_blocks: vec![],
                    implements: implements.unwrap_or_default(),
                    variants: vec![],
                    class,
                    name,
                    fields: vec![],

                    lifetimes: lt.into_iter().map(|x| x.0).collect(),
                    move_only: false,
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
            },
        )
        .boxed();
    let variant = name.then(
        param
            .clone()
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
                    trait_blocks: vec![],
                    implements: vec![],
                    lifetimes: lt.into_iter().map(|x| x.0).collect(),
                    move_only: false,
                    destructor: None,
                },
                vec![],
            )
        })
        .boxed();
    let abi = word("extern").then(just(Text("C".into())));
    let foreign = signature(false)
        .then(
            word("variadic")
                .ignore_then(select! {Number(n)=>n}.delimited_by(just(Open), just(Close)))
                .or_not(),
        )
        .map(|(mut f, fixed)| {
            f.foreign = Some(Foreign {
                symbol: f.name.0.clone(),
                fixed,
            });
            f
        });
    let extern_block = abi
        .clone()
        .ignore_then(
            visibility
                .clone()
                .then(foreign.clone())
                .separated_by(just(Sep).repeated().at_least(1))
                .allow_leading()
                .allow_trailing()
                .at_least(1)
                .collect::<Vec<_>>()
                .delimited_by(just(Begin), just(End)),
        )
        .boxed();
    let item = visibility
        .or(just(Pub).or_not().then_ignore(word("struct").rewind()))
        .then(
            trait_decl.map(Err).or(record
                .or(enumeration)
                .map(Ok)
                .or(abi.ignore_then(foreign).or(function(false)).map(Err))
                .map(Ok)),
        );
    let alias = just(As).ignore_then(name).or_not();
    let selection = just(Dot).ignore_then(
        name.then(alias.clone())
            .separated_by(just(Comma))
            .at_least(1)
            .allow_trailing()
            .collect::<Vec<_>>()
            .delimited_by(just(Begin), just(End)),
    );
    let import = just(Bake)
        .ignore_then(
            select! {Text(s)=>(s,true)}
                .or(path.map(|(p, _)| (p, false)))
                .then(
                    selection
                        .map(|items| (None, items))
                        .or(alias.map(|a| (a, vec![]))),
                )
                .delimited_by(just(Open), just(Close)),
        )
        .map_with(|((path, literal), (alias, members)), e| Import {
            path,
            literal,
            alias,
            members,
            span: e.span(),
        })
        .then_ignore(sep.clone().at_least(1).ignored().or(end().ignored()));
    sep.ignore_then(import.repeated().collect::<Vec<_>>())
        .then(
            implementation
                .map(Err)
                .or(test.map(Err).or(item.map(Ok)).map(Ok))
                .map(Ok)
                .or(extern_block.map(Err))
                .separated_by(just(Sep).repeated().at_least(1))
                .allow_trailing()
                .collect::<Vec<_>>(),
        )
        .map(|(imports, items)| {
            let mut exports = vec![];
            let mut p = Program {
                traits: vec![],
                io: imports.iter().any(|i| {
                    i.path == "std.io" && !i.literal && i.alias.is_none() && i.members.is_empty()
                }),
                functions: vec![],
                records: vec![],
            };
            let mut tests = vec![];
            let mut declarations = Vec::new();
            let mut blocks = Vec::new();
            for item in items {
                match item {
                    Ok(Ok(d)) => declarations.push(d),
                    Ok(Err(block)) => blocks.push(block),
                    Err(imports) => {
                        for (vis, f) in imports {
                            declarations.push(Ok((vis, Ok(Err(f)))));
                        }
                    }
                }
            }
            // Attach methods before assigning function indices so drop and Self
            // follow the same rules for inline and separate declarations.
            for ((((lt, params), bound), (target, (args, types))), mut methods) in blocks {
                let Some((record, functions)) = declarations.iter_mut().find_map(|d| {
                    if let Ok((_, Ok(Ok(pair)))) = d
                        && pair.0.name.0 == target.0
                        && pair.0.variants.is_empty()
                    {
                        Some(pair)
                    } else {
                        None
                    }
                }) else {
                    return Err((target.1, format!("unknown impl target '{}'", target.0)));
                };
                let names = |xs: &[TypeParam]| xs.iter().map(|x| x.0.0.clone()).collect::<Vec<_>>();
                let declared = names(&record.generics);
                let lifetimes = record
                    .lifetimes
                    .iter()
                    .map(|n| n.0.clone())
                    .collect::<Vec<_>>();
                if names(&params) != declared
                    || names(&types) != declared
                    || names(&lt) != lifetimes
                    || names(&args) != lifetimes
                    || params.iter().chain(&types).any(|(_, b)| b.is_some())
                {
                    return Err((
                        target.1,
                        "impl must repeat the record parameters in declaration order".into(),
                    ));
                }
                if let Some(bound) = bound {
                    for f in &mut methods {
                        f.public = true;
                    }
                    record
                        .trait_blocks
                        .push((bound.1, methods.iter().map(|f| f.name.clone()).collect()));
                    record.implements.push(bound);
                }
                functions.extend(methods);
            }
            for declaration in declarations {
                let (vis, item) = match declaration {
                    Ok(item) => item,
                    Err(test) => {
                        tests.push(test);
                        continue;
                    }
                };
                if vis.is_some() {
                    exports.push(match &item {
                        Err(t) => t.name.clone(),
                        Ok(Ok((r, _))) => r.name.clone(),
                        Ok(Err(f)) => f.name.clone(),
                    });
                }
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
                    Err(mut f) => {
                        f.public = vis.is_some();
                        p.functions.push(f)
                    }
                }
            }
            Ok(Module {
                tests,
                program: p,
                imports,
                exports,
            })
        })
}

pub fn parse(source: &str) -> Result<Program, Error> {
    let module = parse_module(source, 0, false)?;
    for i in module.imports {
        if i.literal || i.path != "std.io" || i.alias.is_some() || !i.members.is_empty() {
            return Err((i.span, "imports require a source file path".into()));
        }
    }
    Ok(module.program)
}

pub fn parse_at(source: &str, offset: usize) -> Result<Module, Error> {
    parse_module(source, offset, true)
}

pub(crate) fn parse_module(
    source: &str,
    offset: usize,
    include_tests: bool,
) -> Result<Module, Error> {
    // A closing angle can touch another closing angle or an assignment.
    // Reassemble adjacent operator tokens only in expression position.
    let mut tokens = vec![];
    for (token, span) in strings::tokenize(source, offset, 0)? {
        // In a tuple projection chain, .0.1 is two fields, not a decimal.
        if let Token::Decimal(ref digits) = token
            && matches!(tokens.last(), Some((Token::Dot, _)))
            && let Some((a, b)) = digits.split_once('.')
            && let (Ok(i), Ok(j)) = (a.parse(), b.parse())
        {
            let dot = span.start + a.len();
            tokens.push((Token::Number(i), (span.start..dot).into()));
            tokens.push((Token::Dot, (dot..dot + 1).into()));
            tokens.push((Token::Number(j), (dot + 1..span.end).into()));
        } else if matches!(token, Token::Shr | Token::Ge) {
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
    let prelude = tokens.iter().any(|(t, _)| match t {
        Token::Question => true,
        Token::Id(n) => matches!(
            n.as_str(),
            "Option" | "Result" | "Some" | "None" | "none" | "Ok" | "Err"
        ),
        _ => false,
    });
    let mut program = parse_tokens(source, &tokens, offset)?;
    closures::expand(&mut program, include_tests)?;
    let heap = tokens
        .iter()
        .any(|(t, _)| matches!(t, Token::Id(n) if n=="List" || n=="Box"));
    if prelude || heap {
        let source = include_str!("../../libraries/std/prelude.b");
        let mut builtins = crate::lexer::lex(source)?;
        // Built-in definitions have no byte offsets in the user's file.
        for (token, span) in &mut builtins {
            // Prelude parameters cannot collide with user-defined type names.
            if let Token::Id(n) = token
                && matches!(n.as_str(), "T" | "E")
            {
                n.insert(0, '$');
            }
            *span = (0..0).into();
        }
        let mut records = parse_tokens(source, &builtins, 0)?.program.records;
        records.append(&mut program.program.records);
        program.program.records = records;
        if heap {
            let source = include_str!("../../libraries/std/heap.b");
            let mut tokens = crate::lexer::lex(source)?;
            for (token, span) in &mut tokens {
                if let Token::Id(n) = token {
                    match n.as_str() {
                        "T" => *n = "$T".into(),
                        "HeapSlot" => *n = "$heap".into(),
                        "storage" => *n = "$storage".into(),
                        _ => {}
                    }
                }
                *span = (0..0).into();
            }
            let builtins = parse_tokens(source, &tokens, 0)?.program;
            // Existing programs may declare their own Box or List.
            for record in builtins.records {
                if program
                    .program
                    .records
                    .iter()
                    .any(|r| r.name.0 == record.name.0)
                {
                    continue;
                }
                program.program.functions.extend(
                    builtins
                        .functions
                        .iter()
                        .filter(|f| f.owner.as_ref() == Some(&record.name.0))
                        .cloned(),
                );
                program.program.records.push(record);
            }
        }
    }
    Ok(program)
}

fn parse_tokens(source: &str, tokens: &[(Token, Span)], offset: usize) -> Result<Module, Error> {
    let eof = (offset + source.len()..offset + source.len()).into();
    // Distinguish an empty initializer from an empty block after a condition.
    let record_names = tokens
        .windows(2)
        .filter_map(|pair| {
            let (Token::Id(name), _) = &pair[1] else {
                return None;
            };
            match &pair[0].0 {
                Token::Type => Some(name.clone()),
                Token::Id(keyword) if keyword == "class" || keyword == "struct" => {
                    Some(name.clone())
                }
                _ => None,
            }
        })
        .collect();
    parser(record_names)
        .parse(tokens.map(eof, |(t, s)| (t, s)))
        .into_result()
        .map_err(|errors| {
            let span = *errors[0].span();
            let found = source
                .get(span.start - offset..span.end - offset)
                .filter(|s| !s.is_empty())
                .unwrap_or("end of file");
            (span, format!("unexpected {found:?}"))
        })?
}
