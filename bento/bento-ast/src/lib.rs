use chumsky::prelude::SimpleSpan;
pub type Span = SimpleSpan<usize>;
pub type Error = (Span, String);
pub type Name = (String, Span);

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
    pub args: Vec<Name>,
}
pub struct Record {
    pub lifetimes: Vec<Name>,
    pub destructor: Option<usize>,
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
    pub bounds: Vec<(Name, Name)>,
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
