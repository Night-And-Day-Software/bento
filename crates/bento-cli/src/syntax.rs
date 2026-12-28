use chumsky::{input::ValueInput, prelude::*};
use logos::Logos;

pub type Span = SimpleSpan<usize>;
pub type Error = (Span, String);
pub type Name = (String, Span);

#[derive(Logos, Clone, Debug, PartialEq)]
#[logos(skip r"[ \t\r]+", skip r"--([^\[\n][^\n]*)?")]
enum Token {
    #[token("--[", block_comment)]
    Comment,

    #[token("true")]
    True,
    #[token("false")]
    False,
    #[token("if")]
    If,
    #[token("else")]
    Else,
    #[token("while")]
    While,
    #[token("loop")]
    Loop,
    #[token("for")]
    For,
    #[token("in")]
    In,
    #[token("break")]
    Break,
    #[token("continue")]
    Continue,
    #[token("type")]
    Type,
    #[token("pub")]
    Pub,
    #[token("@")]
    At,
    #[token("..")]
    Range,
    #[token("..=")]
    Inclusive,
    #[token("==")]
    Equal,
    #[token("!=")]
    NotEqual,
    #[token("<")]
    Less,
    #[token(">")]
    Greater,
    #[token("<=")]
    Le,
    #[token(">=")]
    Ge,
    #[token("@bake")]
    Bake,
    #[token("declare")]
    Declare,
    #[token("const")]
    Const,
    #[token("var")]
    Var,
    #[token("return")]
    Return,
    #[token("ref")]
    Ref,
    #[token("mut")]
    Mut,
    #[token("move")]
    Move,
    #[token("string")]
    Str,
    #[regex(r#""[^"\\\n\r\x00]*""#, |l| l.slice()[1..l.slice().len()-1].to_owned())]
    Text(String),
    #[token("int")]
    Int,
    #[regex("[a-zA-Z_][a-zA-Z0-9_]*", |l| l.slice().to_owned())]
    Id(String),
    #[regex("[0-9]+", |l| l.slice().parse::<i64>().ok())]
    Number(i64),
    #[token("(")]
    Open,
    #[token(")")]
    Close,
    #[token("{")]
    Begin,
    #[token("}")]
    End,
    #[token(":")]
    Colon,
    #[token(",")]
    Comma,
    #[token(".")]
    Dot,
    #[token("+")]
    Plus,
    #[token("+=")]
    AddAssign,
    #[token("=")]
    Assign,
    #[token(";")]
    #[token("\n")]
    Sep,
}

fn block_comment(lexer: &mut logos::Lexer<'_, Token>) -> logos::FilterResult<(), ()> {
    if let Some(end) = lexer.remainder().find("]--") {
        lexer.bump(end + 3);
        logos::FilterResult::Skip
    } else {
        logos::FilterResult::Error(())
    }
}

#[derive(Clone, Copy)]
pub enum Comparison {
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}
#[derive(Clone)]
pub struct Annotation {
    pub name: Name,
    pub mode: Mode,
    pub lifetime: Option<Name>,
}
pub struct Record {
    pub name: Name,
    pub fields: Vec<(Name, Annotation)>,
}
pub struct Program {
    pub records: Vec<Record>,
    pub io: bool,
    pub functions: Vec<Function>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    Boolean,
    Int,
    String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Owned,
    Shared,
    Exclusive,
}
pub struct Function {
    pub name: Name,
    pub lifetimes: Vec<Name>,
    pub params: Vec<(Name, Annotation)>,
    pub result: Option<Annotation>,
    pub body: Vec<Statement>,
}
pub enum Statement {
    Bind(bool, Name, Option<Annotation>, Option<Expr>),
    If(Expr, Vec<Statement>, Vec<Statement>),
    While(Option<Expr>, Vec<Statement>),
    For(Name, Expr, Expr, bool, Vec<Statement>),
    Jump(Span, bool),
    Block(Vec<Statement>),
    Assign(Name, bool, Expr),
    Print(Span, Expr),
    Return(Span, Option<Expr>),
    Call(Name, Vec<Expr>),
}
#[derive(Clone)]
pub enum Expr {
    Boolean(bool),
    Record(Name, Vec<(Name, Expr)>),
    Compare(Comparison, Box<Expr>, Box<Expr>),
    String(String),
    Clone(Name),
    Move(Name),
    Borrow(Name, Mode),
    Number(i64),
    Local(Name),
    Add(Box<Expr>, Box<Expr>),
    Call(Name, Vec<Expr>),
}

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
    let annotation = just(Colon)
        .ignore_then(borrow.clone().then(lifetime.clone().or_not()).or_not())
        .then(ty)
        .map(|(spec, name)| {
            let (mode, lifetime) = spec.unwrap_or((Mode::Owned, None));
            Annotation {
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
        .separated_by(just(Comma))
        .at_least(1)
        .collect()
        .delimited_by(just(Less), just(Greater))
        .or_not();
    let function = name
        .then(lifetimes)
        .then(params)
        .then(annotation.or_not())
        .then(body)
        .map(|((((name, lt), params), result), body)| Function {
            name,
            lifetimes: lt.unwrap_or_default(),
            params,
            result,
            body,
        });
    let record = just(Type)
        .ignore_then(name)
        .then(
            just(Pub)
                .or_not()
                .ignore_then(param)
                .separated_by(sep.clone().at_least(1))
                .at_least(1)
                .allow_leading()
                .allow_trailing()
                .collect()
                .delimited_by(just(Begin), just(End)),
        )
        .map(|(name, fields)| Record { name, fields });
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
                    Ok(r) => p.records.push(r),
                    Err(f) => p.functions.push(f),
                }
            }
            p
        })
}

pub fn parse(source: &str) -> Result<Program, Error> {
    let tokens = Token::lexer(source)
        .spanned()
        .map(|(t, s)| {
            let span: Span = s.into();
            t.map(|t| (t, span)).map_err(|_| {
                (
                    span,
                    if &source[span.start..span.end] == "--[" {
                        "unterminated multiline comment"
                    } else {
                        "invalid token or out-of-range integer"
                    }
                    .into(),
                )
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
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
