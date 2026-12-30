use chumsky::prelude::SimpleSpan;
pub type Span = SimpleSpan<usize>;
pub type Error = (Span, String);
pub type Name = (String, Span);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    WrapAdd,
    WrapSub,
    WrapMul,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    BitAnd,
    BitOr,
    Xor,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    And,
    Or,
    Neg,
    Not,
    Invert,
}
impl Op {
    pub fn comparison(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Ne | Self::Lt | Self::Gt | Self::Le | Self::Ge
        )
    }
    pub fn accepts(self, t: Ty) -> bool {
        use Op::*;
        match self {
            And | Or | Not => t == Ty::Boolean,
            Eq | Ne => !t.is_owner(),
            Lt | Le | Gt | Ge => t.numeric() || t == Ty::Char,
            Neg => t.signed() || t.float(),
            Add | Sub | Mul | Div | Rem => t.numeric(),
            _ => t.integer(),
        }
    }
}
#[derive(Clone, Debug)]
pub struct Annotation {
    pub name: Name,
    pub mode: Mode,
    pub lifetime: Option<Name>,
    pub args: Vec<Name>,
}
#[derive(Clone, Debug)]
pub struct Field {
    pub name: Name,
    pub annotation: Annotation,
    pub public: bool,
    pub default: Option<Expr>,
}
#[derive(Clone, Debug)]
pub struct Variant {
    pub name: Name,
    pub fields: std::ops::Range<usize>,
}
#[derive(Clone, Debug)]
pub struct Arm {
    pub variant: Name,
    pub bindings: Vec<Name>,
    pub body: Vec<Statement>,
}
#[derive(Clone, Debug)]
pub struct Trait {
    pub name: Name,
    pub methods: Vec<Function>,
}
pub type TypeParam = (Name, Option<Name>);
#[derive(Clone, Debug)]
pub struct Record {
    pub generics: Vec<TypeParam>,
    pub trait_blocks: Vec<(Span, Vec<Name>)>,
    pub implements: Vec<Name>,
    pub variants: Vec<Variant>,
    pub class: bool,
    pub lifetimes: Vec<Name>,
    pub move_only: bool,
    pub destructor: Option<usize>,
    pub name: Name,
    pub fields: Vec<Field>,
}
#[derive(Clone, Debug)]
pub struct Program {
    pub traits: Vec<Trait>,
    pub records: Vec<Record>,
    pub io: bool,
    pub functions: Vec<Function>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    I8,
    I16,
    I32,
    Int,
    I128,
    U8,
    U16,
    U32,
    U64,
    U128,
    Isize,
    Usize,
    F32,
    F64,
    Char,
    Boolean,
    String,
    Ptr(&'static Pointer),
    Heap,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pointer {
    pub element: Ty,
    pub mutable: bool,
    name: &'static str,
}
macro_rules! pointer {
    ($element:expr, $mutable:expr, $name:expr) => {
        Ty::Ptr(&Pointer {
            element: $element,
            mutable: $mutable,
            name: $name,
        })
    };
}
macro_rules! pointers {
    ($($ty:ident => $name:literal),*) => {
        &[$(
            pointer!(Ty::$ty, false, concat!("*const ",$name)),
            pointer!(Ty::$ty, true, concat!("*mut ",$name)),
            pointer!(pointer!(Ty::$ty, false, concat!("*const ",$name)), false, concat!("*const *const ",$name)),
            pointer!(pointer!(Ty::$ty, true, concat!("*mut ",$name)), false, concat!("*const *mut ",$name)),
            pointer!(pointer!(Ty::$ty, false, concat!("*const ",$name)), true, concat!("*mut *const ",$name)),
            pointer!(pointer!(Ty::$ty, true, concat!("*mut ",$name)), true, concat!("*mut *mut ",$name)),
        )*]
    };
}
impl Ty {
    pub const POINTERS: &'static [Ty] = pointers!(
        U8 => "u8", I8 => "i8", U16 => "u16", I16 => "i16",
        U32 => "u32", I32 => "i32", U64 => "u64", Int => "int",
        Usize => "usize", Isize => "isize", F32 => "f32", F64 => "f64",
        U128 => "u128", I128 => "i128"
    );
    pub fn c_abi(self) -> bool {
        self.pointer() || self.float() || self.integer() && self.bits() <= 64
    }
    pub fn pointer(self) -> bool {
        matches!(self, Self::Ptr(_))
    }

    pub fn is_owner(self) -> bool {
        matches!(self, Self::String | Self::Heap)
    }
    pub const ALL: [Self; 17] = [
        Self::I8,
        Self::I16,
        Self::I32,
        Self::Int,
        Self::I128,
        Self::U8,
        Self::U16,
        Self::U32,
        Self::U64,
        Self::U128,
        Self::Isize,
        Self::Usize,
        Self::F32,
        Self::F64,
        Self::Char,
        Self::Boolean,
        Self::String,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::I8 => "i8",
            Self::I16 => "i16",
            Self::I32 => "i32",
            Self::Int => "int",
            Self::I128 => "i128",
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::U128 => "u128",
            Self::Isize => "isize",
            Self::Usize => "usize",
            Self::F32 => "f32",
            Self::F64 => "f64",
            Self::Char => "char",
            Self::Boolean => "boolean",
            Self::String => "string",
            Self::Ptr(p) if !p.mutable && p.element == Self::U8 => "cstr",
            Self::Ptr(p) => p.name,
            Self::Heap => "$heap",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        if s == Self::Heap.name() {
            return Some(Self::Heap);
        }
        Self::ALL
            .into_iter()
            .chain(Self::POINTERS.iter().copied())
            .find(|t| t.name() == s)
    }
    pub fn float(self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }
    pub fn signed(self) -> bool {
        matches!(
            self,
            Self::I8 | Self::I16 | Self::I32 | Self::Int | Self::I128 | Self::Isize
        )
    }
    pub fn integer(self) -> bool {
        self.signed()
            || matches!(
                self,
                Self::U8 | Self::U16 | Self::U32 | Self::U64 | Self::U128 | Self::Usize
            )
    }
    pub fn numeric(self) -> bool {
        self.integer() || self.float()
    }
    pub fn bits(self) -> u32 {
        match self {
            Self::I8 | Self::U8 => 8,
            Self::I16 | Self::U16 => 16,
            Self::I32 | Self::U32 | Self::F32 | Self::Char => 32,
            Self::I128 | Self::U128 => 128,
            _ => 64,
        }
    }
    pub fn can_cast(self, to: Ty) -> bool {
        self.pointer() && (to == Self::Usize || to.pointer())
            || self == Self::Usize && to.pointer()
            || self.numeric() && to.numeric()
            || self == Self::Char && to.integer()
            || self.integer() && to == Self::Char
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Owned,
    Shared,
    Exclusive,
}
#[derive(Clone, Debug)]
pub struct Foreign {
    pub symbol: String,
    pub fixed: Option<u128>,
}
#[derive(Clone, Debug)]
pub struct Function {
    pub foreign: Option<Foreign>,
    /// Parameter-dependent compile.prevent conditions retained for call checking.
    pub hybrid_conditions: Vec<(Expr, Span)>,
    pub test: Option<String>,
    pub generics: Vec<TypeParam>,
    pub never: bool,
    pub public: bool,
    pub owner: Option<String>,
    pub name: Name,
    pub lifetimes: Vec<Name>,
    pub bounds: Vec<(Name, Name)>,
    pub params: Vec<(Name, Annotation)>,
    pub result: Option<Annotation>,
    pub body: Vec<Statement>,
}
#[derive(Clone, Debug)]
pub enum Statement {
    Closure(
        bool,
        Name,
        Option<Annotation>,
        Vec<(Mode, Name)>,
        Vec<(Name, Annotation)>,
        Annotation,
        Vec<Statement>,
    ),
    Match(Span, Expr, Vec<Arm>),
    Proof(Span, Vec<(Expr, Span)>, Vec<Statement>),
    Bind(bool, Name, Option<Annotation>, Option<Expr>),
    If(Expr, Vec<Statement>, Vec<Statement>),
    While(Option<Expr>, Vec<Statement>),
    For(Name, Expr, Expr, bool, Vec<Statement>),
    Jump(Span, bool),
    Unsafe(Vec<Statement>),
    Block(Vec<Statement>),
    IndexedCall(Expr),
    IndexedAssign(Name, Vec<Expr>, Option<Op>, Expr),
    Assign(Name, Option<Op>, Expr),
    Print(Span, Expr),
    Return(Span, Option<Expr>),
    Call(Name, Vec<Expr>),
}
#[derive(Clone, Debug)]
pub enum Expr {
    Project(Box<Expr>, Name, Vec<Expr>),
    Indexed(Box<Expr>, Vec<Expr>),
    Try(Box<Expr>, Span),
    Boolean(bool),
    Record(Name, Vec<(Name, Expr)>),
    Binary(Op, Box<Expr>, Box<Expr>),
    CString(String),
    String(String),
    Clone(Name),
    Move(Name),
    Borrow(Name, Mode),
    Number(u128),
    Decimal(String),
    Char(char),
    Local(Name),
    Unary(Op, Box<Expr>),
    Cast(Box<Expr>, Name),
    Call(Name, Vec<Expr>),
}

#[derive(Clone, Copy, Debug)]
pub struct Format {
    pub width: u16,
    pub zero: bool,
    pub precision: Option<u8>,
    pub style: u8,
}

impl Format {
    pub fn accepts(self, t: Ty) -> bool {
        !matches!(t, Ty::Heap | Ty::Ptr(_))
            && (!self.zero || t.numeric())
            && match self.style {
                b'x' | b'X' | b'b' | b'o' | b'd' => t.integer() && self.precision.is_none(),
                b'f' | b'e' | b'E' => t.float(),
                0 => self.precision.is_none() || t.float(),
                _ => false,
            }
    }
}
