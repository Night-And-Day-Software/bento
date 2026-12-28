use bento_ast::{Error, Span};
use logos::Logos;
#[derive(Logos, Clone, Debug, PartialEq)]
#[logos(skip r"[ \t\r]+", skip r"--([^\[\n][^\n]*)?")]
pub enum Token {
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

pub fn lex(source: &str) -> Result<Vec<(Token, Span)>, Error> {
    Token::lexer(source)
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
        .collect::<Result<Vec<_>, Error>>()
}
