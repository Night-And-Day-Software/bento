use bento_ast::{Error, Span};
use logos::Logos;
#[derive(Logos, Clone, Debug, PartialEq)]
#[logos(skip r"[ \t\r]+", skip r"--([^\[\n][^\n]*)?")]
pub enum Token {
    #[token("--[", block_comment)]
    Comment,

    #[token("?")]
    Question,
    #[token("trait")]
    Trait,
    #[token("enum")]
    Enum,
    #[token("match")]
    Match,
    #[token("case")]
    Case,
    #[token("proof")]
    Proof,
    #[token("incorrect")]
    Incorrect,
    #[token("result")]
    ResultValue,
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
    #[regex("[0-9]+", |l| l.slice().parse::<u128>().ok())]
    Number(u128),
    #[token("[")]
    LeftBracket,
    #[token("]")]
    RightBracket,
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
    #[token("-")]
    Minus,
    #[token("*")]
    Star,
    #[token("/")]
    Slash,
    #[token("%")]
    Percent,
    #[token("&&")]
    And,
    #[token("||")]
    Or,
    #[token("!")]
    Bang,
    #[token("&")]
    Amp,
    #[token("|")]
    Pipe,
    #[token("^")]
    Caret,
    #[token("~")]
    Tilde,
    #[token("<<")]
    Shl,
    #[token(">>")]
    Shr,
    #[token("-=")]
    SubAssign,
    #[token("*=")]
    MulAssign,
    #[token("/=")]
    DivAssign,
    #[token("%=")]
    RemAssign,
    #[token("as")]
    As,
    #[regex(r"[0-9]+(\.[0-9]+([eE][+-]?[0-9]+)?|[eE][+-]?[0-9]+)", |l| l.slice().to_owned())]
    Decimal(String),
    #[regex(r"'[^'\n\r\\]'", |l| l.slice().chars().nth(1))]
    #[regex(r"'\\[nrt0'\\]'", |l| match l.slice().as_bytes()[2] {
        b'n'=>'\n', b'r'=>'\r', b't'=>'\t', b'0'=>'\0', c=>c as char
    })]
    Char(char),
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
