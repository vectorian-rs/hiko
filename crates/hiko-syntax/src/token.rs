use crate::span::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Literals
    IntLit(i64),
    FloatLit(f64),
    WordLit(u64),
    StringLit(String),
    CharLit(char),
    /// `$"..."`, boxed so it does not grow every token.
    Template(Box<Template>),

    // Identifiers
    Ident(String),      // lowercase-initial
    UpperIdent(String), // uppercase-initial (constructors)
    TyVar(String),      // 'a, 'b, etc.

    // Keywords
    Val,
    Fun,
    Fn,
    Let,
    In,
    End,
    If,
    Then,
    Else,
    Case,
    Of,
    Datatype,
    Type,
    Local,
    And,
    Rec,
    Import,
    Use,
    Signature,
    Sig,
    Structure,
    Struct,
    True,
    False,
    Not,
    Andalso,
    Orelse,
    Mod,
    As,
    Effect,
    Handle,
    With,
    Perform,
    Resume,
    Return,

    // Operators (arithmetic)
    Plus,  // +
    Minus, // -
    Star,  // *
    Slash, // /

    // Operators (String)
    Caret, // ^

    // Operators (comparison)
    Lt, // <
    Gt, // >
    Le, // <=
    Ge, // >=

    // Operators (equality, scalar only)
    Eq, // =
    Ne, // <>

    // Other operators
    Tilde,      // ~ (unary negation)
    ColonColon, // ::
    PipeGt,     // |>
    Arrow,      // =>
    ThinArrow,  // ->
    Bar,        // |

    // Delimiters
    LParen,     // (
    RParen,     // )
    LBracket,   // [
    RBracket,   // ]
    LBrace,     // {
    RBrace,     // }
    Comma,      // ,
    Dot,        // .
    Colon,      // :
    ColonGt,    // :>
    Semicolon,  // ;
    Underscore, // _
    Hash,       // #

    // Special
    Eof,
}

/// A lexed `$"..."`: `raw` is the source between the quotes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Template {
    pub raw: String,
    pub parts: Vec<TemplatePart>,
}

/// A part of a lexed `$"..."`. Text has its escapes and `{{`/`}}` decoded
/// and is never empty; a hole is a value name, spanned at the name.
#[derive(Debug, Clone, PartialEq)]
pub enum TemplatePart {
    Text(String, Span),
    Hole(String, Span),
}

impl TokenKind {
    pub fn keyword_from_str(s: &str) -> Option<TokenKind> {
        match s {
            "val" => Some(TokenKind::Val),
            "fun" => Some(TokenKind::Fun),
            "fn" => Some(TokenKind::Fn),
            "let" => Some(TokenKind::Let),
            "in" => Some(TokenKind::In),
            "end" => Some(TokenKind::End),
            "if" => Some(TokenKind::If),
            "then" => Some(TokenKind::Then),
            "else" => Some(TokenKind::Else),
            "case" => Some(TokenKind::Case),
            "of" => Some(TokenKind::Of),
            "datatype" => Some(TokenKind::Datatype),
            "type" => Some(TokenKind::Type),
            "local" => Some(TokenKind::Local),
            "and" => Some(TokenKind::And),
            "rec" => Some(TokenKind::Rec),
            "import" => Some(TokenKind::Import),
            "use" => Some(TokenKind::Use),
            "signature" => Some(TokenKind::Signature),
            "sig" => Some(TokenKind::Sig),
            "structure" => Some(TokenKind::Structure),
            "struct" => Some(TokenKind::Struct),
            "true" => Some(TokenKind::True),
            "false" => Some(TokenKind::False),
            "not" => Some(TokenKind::Not),
            "andalso" => Some(TokenKind::Andalso),
            "orelse" => Some(TokenKind::Orelse),
            "mod" => Some(TokenKind::Mod),
            "as" => Some(TokenKind::As),
            "effect" => Some(TokenKind::Effect),
            "handle" => Some(TokenKind::Handle),
            "with" => Some(TokenKind::With),
            "perform" => Some(TokenKind::Perform),
            "resume" => Some(TokenKind::Resume),
            "return" => Some(TokenKind::Return),
            _ => None,
        }
    }
}
