use crate::intern::{StringInterner, Symbol};
use crate::span::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct RecordField<T> {
    pub label: Symbol,
    pub label_span: Span,
    pub value: T,
}

impl<T> RecordField<T> {
    pub fn map(self, f: impl FnOnce(T) -> T) -> Self {
        Self {
            value: f(self.value),
            ..self
        }
    }
}

pub const MAX_RECORD_FIELDS: usize = u8::MAX as usize;

/// Source indices in the runtime product's canonical label order.
pub fn record_order<T>(fields: &[RecordField<T>], interner: &StringInterner) -> Vec<usize> {
    let mut order: Vec<_> = (0..fields.len()).collect();
    order.sort_unstable_by_key(|&i| interner.resolve(fields[i].label));
    order
}

// ── Expressions ──────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    IntLit(i64),
    /// A computed constant, not a source literal eligible for range checking.
    FoldedInt(i64),
    FloatLit(f64),
    WordLit(u64),
    StringLit(String),
    CharLit(char),
    BoolLit(bool),
    Unit,
    /// `$"..."`: `raw` is the source between the quotes, kept for the
    /// formatter; `lowered` is the equivalent `^` expression, which replaces
    /// the node in desugaring.
    Template {
        raw: String,
        lowered: Box<Expr>,
    },
    Var(Symbol),
    Constructor(Symbol),
    Tuple(Vec<Expr>),
    Record(Vec<RecordField<Expr>>),
    Project(Box<Expr>, Symbol, Span),
    List(Vec<Expr>),
    Cons(Box<Expr>, Box<Expr>),
    BinOp(BinOp, Box<Expr>, Box<Expr>),
    UnaryNeg(Box<Expr>),
    Not(Box<Expr>),
    App(Box<Expr>, Box<Expr>),
    Fn(Pat, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    Let(Vec<Decl>, Box<Expr>),
    Case(Box<Expr>, Vec<(Pat, Expr)>),
    Ann(Box<Expr>, TypeExpr),
    Paren(Box<Expr>),
    /// `perform EffectName arg`
    Perform(Symbol, Box<Expr>),
    /// `handle body with return x => e | Effect x k => e`
    Handle {
        body: Box<Expr>,
        return_var: Symbol,
        return_body: Box<Expr>,
        handlers: Vec<EffectHandler>,
    },
    /// `resume k value`
    Resume(Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    // Generic arithmetic (produced by parser, resolved by type checker)
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    // Generic comparison (produced by parser, resolved by type checker)
    Lt,
    Gt,
    Le,
    Ge,
    // Int arithmetic (produced by type checker)
    AddInt,
    SubInt,
    MulInt,
    DivInt,
    ModInt,
    // Int comparison (produced by type checker)
    LtInt,
    GtInt,
    LeInt,
    GeInt,
    // Word arithmetic (produced by type checker)
    AddWord,
    SubWord,
    MulWord,
    DivWord,
    ModWord,
    // Word comparison (produced by type checker)
    LtWord,
    GtWord,
    LeWord,
    GeWord,
    // String
    ConcatStr,
    // Equality (scalar only)
    Eq,
    Ne,
    // Short-circuit boolean
    Andalso,
    Orelse,
    // Pipeline
    Pipe,
}

// ── Declarations ─────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct Decl {
    pub kind: DeclKind,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportSelector {
    Value(Symbol, Span),
    Type(Symbol, Span),
}

#[derive(Debug, Clone, PartialEq)]
pub enum DeclKind {
    /// `val p = e`
    Val(Pat, Expr),
    /// `val rec f = fn x => e`
    ValRec(Symbol, Expr),
    /// `fun f x1 x2 ... = e` (simple, possibly mutual via `and`)
    Fun(Vec<FunBinding>),
    /// `datatype T(a, b) = C1 of a | C2 | ...`
    Datatype(DatatypeDecl),
    /// `type T(a, b) = a * b`
    TypeAlias(TypeAliasDecl),
    /// `local d1 in d2 end`
    Local(Vec<Decl>, Vec<Decl>),
    /// `import Foo.Bar`
    Import(Symbol),
    /// `import Foo.Bar (type Name1, Name2, ...)`
    ImportWithNames(Symbol, Vec<ImportSelector>),
    /// `signature NAME = sig val x : t ... end`
    Signature(SignatureDecl),
    /// `structure Name [: SIG] = struct ... end`
    Structure {
        name: Symbol,
        signature: Option<Symbol>,
        opaque: bool,
        decls: Vec<Decl>,
    },
    /// Internal-only: an abstract exported type introduced by opaque module sealing.
    AbstractType(AbstractTypeDecl),
    /// Internal-only: bind a public exported name to an internal definition with a sealed type.
    ExportVal {
        public_name: Symbol,
        internal_name: Symbol,
        ty: TypeExpr,
    },
    /// `effect Yield of int`
    Effect(Symbol, Option<TypeExpr>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SignatureDecl {
    pub name: Symbol,
    pub specs: Vec<SignatureSpec>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SignatureSpec {
    Type {
        tyvars: Vec<Symbol>,
        name: Symbol,
        span: Span,
    },
    Val {
        name: Symbol,
        ty: TypeExpr,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct AbstractTypeDecl {
    pub tyvars: Vec<Symbol>,
    pub name: Symbol,
    pub implementation: Option<Symbol>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunBinding {
    pub name: Symbol,
    pub clauses: Vec<FunClause>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunClause {
    pub pats: Vec<Pat>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DatatypeDecl {
    pub tyvars: Vec<Symbol>,
    pub name: Symbol,
    pub constructors: Vec<ConDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConDecl {
    pub name: Symbol,
    pub payload: Option<TypeExpr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeAliasDecl {
    pub tyvars: Vec<Symbol>,
    pub name: Symbol,
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectHandler {
    pub effect_name: Symbol,
    pub payload_var: Symbol,
    pub cont_var: Symbol,
    pub body: Expr,
    pub span: Span,
}

// ── Patterns ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct Pat {
    pub kind: PatKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PatKind {
    Wildcard,
    Var(Symbol),
    IntLit(i64),
    FloatLit(f64),
    WordLit(u64),
    StringLit(String),
    CharLit(char),
    BoolLit(bool),
    Unit,
    Tuple(Vec<Pat>),
    Record(Vec<RecordField<Pat>>),
    Constructor(Symbol, Option<Box<Pat>>),
    Cons(Box<Pat>, Box<Pat>),
    List(Vec<Pat>),
    Ann(Box<Pat>, TypeExpr),
    /// Success binder and named target of a two-arm checked range case.
    InRange(Symbol, TypeExpr),
    As(Symbol, Box<Pat>),
    Paren(Box<Pat>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IntBound {
    pub value: i64,
    pub span: Span,
}

// ── Type expressions (surface syntax) ────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct TypeExpr {
    pub kind: TypeExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeExprKind {
    /// Only permitted as the complete RHS of a nullary type alias.
    IntRange(Box<[IntBound; 2]>),
    /// A named type: `int`, `bool`, `option`, etc.
    Named(Symbol),
    /// A type variable: `'a`
    Var(Symbol),
    /// Type application: `'a list`, `('a, 'b) either`
    App(Symbol, Vec<TypeExpr>),
    /// Arrow: `a -> b`
    Arrow(Box<TypeExpr>, Box<TypeExpr>),
    /// Tuple: `a * b * c`
    Tuple(Vec<TypeExpr>),
    Record(Vec<RecordField<TypeExpr>>),
    /// Parenthesized
    Paren(Box<TypeExpr>),
}

// ── Program ──────────────────────────────────────────────────────────

pub struct Program {
    pub decls: Vec<Decl>,
    pub interner: crate::intern::StringInterner,
}

impl std::fmt::Debug for Program {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Program")
            .field("decls", &self.decls)
            .finish()
    }
}
