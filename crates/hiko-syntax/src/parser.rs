use crate::ast::*;
use crate::intern::{StringInterner, Symbol};
use crate::span::Span;
use crate::token::{Template, Token, TokenKind};
use std::collections::HashSet;

mod decl;
mod expr;
mod pattern;
mod types;

#[cfg(test)]
mod tests;

const IMPORT_POSITION: &str =
    "import must come before the first declaration; move it to the top of the file";

/// Legacy names reserved in source type-variable positions, including binders.
/// Editor grammars must reject these without reserving them as value names.
pub const RESERVED_LOWERCASE_TYPES: &[&str] = &[
    "int", "float", "word", "bool", "string", "char", "unit", "bytes", "rng", "list", "pid",
    "option", "result", "natural", "positive",
];

#[derive(Debug, Clone)]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

/// Maximum depth of the AST a program may produce, counting every
/// declaration, expression, pattern and type node on the path from a
/// top-level declaration. Every pass after the parser recurses over the
/// tree, so this bounds their stack use too. The parser's own recursion is
/// held to the same limit.
const MAX_NESTING_DEPTH: u32 = 256;

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    /// Number of `nested` parse steps currently open.
    depth: u32,
    /// Deepest level reached since the innermost open operator chain
    /// started, including the levels that finished chains add below their
    /// operands. See `Chain`.
    peak: u32,
    /// Set after an `fn`, `if`, `case` or `handle` expression. These extend
    /// as far right as they can, so nothing may follow one as an operand:
    /// no operator and no argument, until the enclosing `parse_expr` ends.
    closed: bool,
    interner: StringInterner,
}

/// An operator chain being parsed, such as `a + b + c` or `f x y`.
///
/// Chains are parsed in a loop, but each link puts the operands one AST level
/// deeper: in `a + b + c` the operand `a` sits two levels below the chain. To
/// keep `(... (x + 1 + ... + 1) ...)` from building a tree hundreds of times
/// deeper than the parser recursed, each chain records how deep its operands
/// went (`Parser::peak`) and adds the levels its links put above them.
struct Chain {
    /// Left-associative chains put the earliest operands deepest,
    /// right-associative ones the latest.
    left_assoc: bool,
    links: u32,
    /// Deepest operand so far, as levels below the chain, minus the link
    /// count for a left-associative chain (see `end_operand`).
    height: i64,
    outer_peak: u32,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            depth: 0,
            peak: 0,
            closed: false,
            interner: StringInterner::new(),
        }
    }

    pub fn with_interner(tokens: Vec<Token>, interner: StringInterner) -> Self {
        Self {
            tokens,
            pos: 0,
            depth: 0,
            peak: 0,
            closed: false,
            interner,
        }
    }

    /// Recover the shared symbol table after a parse error. Successful
    /// `parse_program` transfers it to the returned program instead.
    pub fn into_interner(self) -> StringInterner {
        self.interner
    }

    // ── Utility ──────────────────────────────────────────────────────

    fn peek(&self) -> &TokenKind {
        &self.tokens[self.pos].kind
    }

    fn span(&self) -> Span {
        self.tokens[self.pos].span
    }

    fn advance(&mut self) {
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
    }

    /// Whether the current token is of the same kind as `kind`, ignoring payloads.
    fn at(&self, kind: &TokenKind) -> bool {
        std::mem::discriminant(self.peek()) == std::mem::discriminant(kind)
    }

    fn eat(&mut self, kind: &TokenKind) -> Option<Span> {
        if self.at(kind) {
            let span = self.span();
            self.advance();
            Some(span)
        } else {
            None
        }
    }

    fn expect(&mut self, kind: &TokenKind, desc: &str) -> Result<Span, ParseError> {
        self.eat(kind)
            .ok_or_else(|| self.err(&format!("expected {desc}")))
    }

    /// Take an identifier, intern it, and advance.
    fn take_symbol(&mut self) -> Symbol {
        let s = match &mut self.tokens[self.pos].kind {
            TokenKind::Ident(s) | TokenKind::UpperIdent(s) => std::mem::take(s),
            _ => String::new(),
        };
        self.advance();
        self.interner.intern(&s)
    }

    /// Take a template payload from the current token and advance.
    fn take_template(&mut self) -> Template {
        let template = match &mut self.tokens[self.pos].kind {
            TokenKind::Template(template) => std::mem::take(&mut **template),
            _ => Template::default(),
        };
        self.advance();
        template
    }

    /// Take a string literal payload from the current token and advance.
    fn take_string_lit(&mut self) -> String {
        let s = match &mut self.tokens[self.pos].kind {
            TokenKind::StringLit(s) => std::mem::take(s),
            _ => String::new(),
        };
        self.advance();
        s
    }

    fn expect_ident(&mut self) -> Result<(Symbol, Span), ParseError> {
        if matches!(self.peek(), TokenKind::Ident(_)) {
            let span = self.span();
            Ok((self.take_symbol(), span))
        } else {
            Err(self.err("expected identifier"))
        }
    }

    fn expect_ident_or_wildcard(&mut self) -> Result<(Symbol, Span), ParseError> {
        if matches!(self.peek(), TokenKind::Ident(_)) {
            let span = self.span();
            Ok((self.take_symbol(), span))
        } else if matches!(self.peek(), TokenKind::Underscore) {
            let span = self.span();
            self.advance();
            Ok((self.interner.intern("_"), span))
        } else {
            Err(self.err("expected identifier or _"))
        }
    }

    fn expect_upper_ident(&mut self) -> Result<(Symbol, Span), ParseError> {
        if matches!(self.peek(), TokenKind::UpperIdent(_)) {
            let span = self.span();
            Ok((self.take_symbol(), span))
        } else {
            Err(self.err("expected constructor name"))
        }
    }

    fn expect_type_name(&mut self) -> Result<(Symbol, Span), ParseError> {
        if matches!(self.peek(), TokenKind::UpperIdent(_)) {
            let span = self.span();
            Ok((self.take_symbol(), span))
        } else {
            Err(self.err("expected an uppercase type name"))
        }
    }

    fn expect_tyvar(&mut self, binder: bool) -> Result<Symbol, ParseError> {
        let TokenKind::Ident(name) = self.peek() else {
            return Err(self.err("expected a lowercase type variable"));
        };
        if !name.as_bytes()[0].is_ascii_lowercase() {
            return Err(self.err("expected a lowercase type variable"));
        }
        if RESERVED_LOWERCASE_TYPES.contains(&name.as_str()) {
            let message = if binder {
                format!("'{name}' is reserved in types; choose another parameter name")
            } else {
                let mut canonical = name.clone();
                canonical[..1].make_ascii_uppercase();
                format!("use {canonical} instead of {name}")
            };
            return Err(self.err(&message));
        }
        Ok(self.take_symbol())
    }

    fn err(&self, message: &str) -> ParseError {
        ParseError {
            message: message.to_string(),
            span: self.span(),
        }
    }

    /// Run a recursive parse step under the nesting limit, so deeply nested
    /// input fails with a parse error instead of overflowing the stack.
    fn nested<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> Result<T, ParseError>,
    ) -> Result<T, ParseError> {
        if self.depth >= MAX_NESTING_DEPTH {
            return Err(self.err("nesting limit exceeded"));
        }
        self.depth += 1;
        self.peak = self.peak.max(self.depth);
        let result = parse(self);
        self.depth -= 1;
        result
    }

    fn begin_chain(&mut self, left_assoc: bool) -> Chain {
        Chain {
            left_assoc,
            links: 0,
            height: 0,
            outer_peak: std::mem::replace(&mut self.peak, self.depth),
        }
    }

    /// Record the operand just parsed. With `n` links in all, operand `k`
    /// ends up at least `n - k` levels below a left-associative chain and
    /// `k` levels below a right-associative one (one less than exact for
    /// all but the extreme operand, which is enough to bound the tree).
    fn end_operand(&mut self, chain: &mut Chain) {
        let below = i64::from(self.peak - self.depth);
        let links = i64::from(chain.links);
        let height = if chain.left_assoc {
            below - links
        } else {
            below + links
        };
        chain.height = chain.height.max(height);
        self.peak = self.depth;
    }

    /// Count one more link. A chain of `MAX_NESTING_DEPTH` links is over the
    /// limit whatever its operands are, so stop before building more.
    fn chain_link(&self, chain: &mut Chain) -> Result<(), ParseError> {
        chain.links += 1;
        if chain.links >= MAX_NESTING_DEPTH {
            return Err(self.err("nesting limit exceeded"));
        }
        Ok(())
    }

    fn end_chain(&mut self, chain: Chain) -> Result<(), ParseError> {
        let height = if chain.left_assoc {
            chain.height + i64::from(chain.links)
        } else {
            chain.height
        };
        let peak = i64::from(self.depth) + height;
        if peak > i64::from(MAX_NESTING_DEPTH) {
            return Err(self.err("nesting limit exceeded"));
        }
        // `peak` is at least `self.depth`: every operand height is >= 0.
        self.peak = chain.outer_peak.max(peak as u32);
        Ok(())
    }

    fn can_start_qualified_path(&self) -> bool {
        matches!(self.peek(), TokenKind::UpperIdent(_))
            && self.pos + 1 < self.tokens.len()
            && matches!(self.tokens[self.pos + 1].kind, TokenKind::Dot)
    }

    fn parse_qualified_symbol(&mut self) -> Result<(Symbol, bool, Span), ParseError> {
        self.parse_qualified_name(false)
    }

    fn parse_qualified_name(
        &mut self,
        stop_at_value: bool,
    ) -> Result<(Symbol, bool, Span), ParseError> {
        let start = self.span();
        let mut parts = Vec::new();

        if !matches!(self.peek(), TokenKind::UpperIdent(_)) {
            return Err(self.err("expected qualified name"));
        }
        parts.push(self.take_symbol());

        while self.eat(&TokenKind::Dot).is_some() {
            match self.peek() {
                TokenKind::Ident(_) if stop_at_value => {
                    parts.push(self.take_symbol());
                    break;
                }
                TokenKind::UpperIdent(_) | TokenKind::Ident(_) => parts.push(self.take_symbol()),
                _ => return Err(self.err("expected name after '.'")),
            }
        }

        let end = self.tokens[self.pos - 1].span;
        let last_name = self.interner.resolve(*parts.last().unwrap()).to_string();
        let is_constructor = last_name
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_uppercase());
        let joined = parts
            .iter()
            .map(|sym| self.interner.resolve(*sym))
            .collect::<Vec<_>>()
            .join(".");
        let sym = self.interner.intern(&joined);
        Ok((sym, is_constructor, start.merge(end)))
    }

    // ── Program ──────────────────────────────────────────────────────

    pub fn parse_program(&mut self) -> Result<Program, ParseError> {
        let mut decls = Vec::new();
        let mut seen_non_import = false;
        while !matches!(self.peek(), TokenKind::Eof) {
            let decl = match self.peek() {
                TokenKind::Signature => self.parse_signature_decl()?,
                TokenKind::Structure => self.parse_structure_decl()?,
                _ => self.parse_decl()?,
            };
            let is_import = matches!(
                decl.kind,
                DeclKind::Import(_) | DeclKind::ImportWithNames(_, _)
            );
            if is_import && seen_non_import {
                return Err(ParseError {
                    message: IMPORT_POSITION.into(),
                    span: decl.span,
                });
            }
            if !is_import {
                seen_non_import = true;
            }
            decls.push(decl);
        }
        for decl in &decls {
            check_decl_nesting(decl, 1)?;
        }
        Ok(Program {
            decls,
            interner: std::mem::take(&mut self.interner),
        })
    }

    fn parse_record_label(&mut self) -> Result<(Symbol, Span), ParseError> {
        if matches!(self.peek(), TokenKind::Ident(name) if name.as_bytes()[0].is_ascii_lowercase())
        {
            self.expect_ident()
        } else {
            Err(self.err("expected lowercase record label"))
        }
    }

    fn parse_record<T>(
        &mut self,
        separator: TokenKind,
        spelling: &str,
        parse: fn(&mut Self) -> Result<T, ParseError>,
    ) -> Result<(Vec<RecordField<T>>, Span), ParseError> {
        let start = self.expect(&TokenKind::LBrace, "{")?;
        let mut fields = Vec::new();
        let mut seen = HashSet::new();
        if !matches!(self.peek(), TokenKind::RBrace) {
            loop {
                if fields.len() == MAX_RECORD_FIELDS {
                    return Err(self.err("record has more than 255 fields"));
                }
                let (label, label_span) = self.parse_record_label()?;
                if !seen.insert(label) {
                    return Err(ParseError {
                        message: format!(
                            "duplicate record field '{}'",
                            self.interner.resolve(label)
                        ),
                        span: label_span,
                    });
                }
                self.expect(&separator, spelling)?;
                fields.push(RecordField {
                    label,
                    label_span,
                    value: parse(self)?,
                });
                if self.eat(&TokenKind::Comma).is_none() {
                    break;
                }
            }
        }
        let end = self.expect(&TokenKind::RBrace, "}")?;
        Ok((fields, start.merge(end)))
    }
}

// ── Nesting check ────────────────────────────────────────────────────
//
// Operator chains and application are parsed in loops, so the parser's
// recursion depth says little about the depth of the tree it builds:
// `1 + 1 + ... + 1` is one parse level but one AST level per `+`. These
// functions walk the finished tree and reject any node deeper than
// `MAX_NESTING_DEPTH`. They stop at the limit, so their own recursion is
// bounded by it.

fn enter(depth: u32, span: Span) -> Result<u32, ParseError> {
    if depth > MAX_NESTING_DEPTH {
        return Err(ParseError {
            message: "nesting limit exceeded".into(),
            span,
        });
    }
    Ok(depth + 1)
}

fn check_decl_nesting(decl: &Decl, depth: u32) -> Result<(), ParseError> {
    let inner = enter(depth, decl.span)?;
    match &decl.kind {
        DeclKind::Val(pat, expr) => {
            check_pat_nesting(pat, inner)?;
            check_expr_nesting(expr, inner)
        }
        DeclKind::ValRec(_, expr) => check_expr_nesting(expr, inner),
        DeclKind::Fun(bindings) => {
            for clause in bindings.iter().flat_map(|binding| &binding.clauses) {
                for pat in &clause.pats {
                    check_pat_nesting(pat, inner)?;
                }
                check_expr_nesting(&clause.body, inner)?;
            }
            Ok(())
        }
        DeclKind::Datatype(dt) => dt
            .constructors
            .iter()
            .filter_map(|con| con.payload.as_ref())
            .try_for_each(|ty| check_type_nesting(ty, inner)),
        DeclKind::TypeAlias(ta) => check_type_nesting(&ta.ty, inner),
        DeclKind::Local(locals, body) => locals
            .iter()
            .chain(body)
            .try_for_each(|decl| check_decl_nesting(decl, inner)),
        DeclKind::Signature(sig) => sig.specs.iter().try_for_each(|spec| match spec {
            SignatureSpec::Val { ty, .. } => check_type_nesting(ty, inner),
            SignatureSpec::Type { .. } => Ok(()),
        }),
        DeclKind::Structure { decls, .. } => decls
            .iter()
            .try_for_each(|decl| check_decl_nesting(decl, inner)),
        DeclKind::ExportVal { ty, .. } => check_type_nesting(ty, inner),
        DeclKind::Effect(_, ty) => ty.iter().try_for_each(|ty| check_type_nesting(ty, inner)),
        DeclKind::Import(_) | DeclKind::ImportWithNames(_, _) => {
            if depth > 1 {
                Err(ParseError {
                    message: IMPORT_POSITION.into(),
                    span: decl.span,
                })
            } else {
                Ok(())
            }
        }
        DeclKind::AbstractType(_) => Ok(()),
    }
}

fn check_expr_nesting(expr: &Expr, depth: u32) -> Result<(), ParseError> {
    let inner = enter(depth, expr.span)?;
    match &expr.kind {
        ExprKind::IntLit(_)
        | ExprKind::FoldedInt(_)
        | ExprKind::FloatLit(_)
        | ExprKind::WordLit(_)
        | ExprKind::StringLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::BoolLit(_)
        | ExprKind::Unit
        | ExprKind::Var(_)
        | ExprKind::Constructor(_) => Ok(()),
        ExprKind::Tuple(elems) | ExprKind::List(elems) => elems
            .iter()
            .try_for_each(|elem| check_expr_nesting(elem, inner)),
        ExprKind::Record(fields) => fields
            .iter()
            .try_for_each(|f| check_expr_nesting(&f.value, inner)),
        ExprKind::Project(e, _, _) => check_expr_nesting(e, inner),
        ExprKind::Cons(lhs, rhs)
        | ExprKind::BinOp(_, lhs, rhs)
        | ExprKind::App(lhs, rhs)
        | ExprKind::Resume(lhs, rhs) => {
            check_expr_nesting(lhs, inner)?;
            check_expr_nesting(rhs, inner)
        }
        ExprKind::UnaryNeg(e)
        | ExprKind::Not(e)
        | ExprKind::Paren(e)
        | ExprKind::Template { lowered: e, .. }
        | ExprKind::Perform(_, e) => check_expr_nesting(e, inner),
        ExprKind::Fn(pat, body) => {
            check_pat_nesting(pat, inner)?;
            check_expr_nesting(body, inner)
        }
        ExprKind::If(cond, then_br, else_br) => {
            check_expr_nesting(cond, inner)?;
            check_expr_nesting(then_br, inner)?;
            check_expr_nesting(else_br, inner)
        }
        ExprKind::Let(decls, body) => {
            for decl in decls {
                check_decl_nesting(decl, inner)?;
            }
            check_expr_nesting(body, inner)
        }
        ExprKind::Case(scrutinee, arms) => {
            check_expr_nesting(scrutinee, inner)?;
            for (pat, body) in arms {
                check_pat_nesting(pat, inner)?;
                check_expr_nesting(body, inner)?;
            }
            Ok(())
        }
        ExprKind::Ann(e, ty) => {
            check_expr_nesting(e, inner)?;
            check_type_nesting(ty, inner)
        }
        ExprKind::Handle {
            body,
            return_body,
            handlers,
            ..
        } => {
            check_expr_nesting(body, inner)?;
            check_expr_nesting(return_body, inner)?;
            handlers
                .iter()
                .try_for_each(|handler| check_expr_nesting(&handler.body, inner))
        }
    }
}

fn check_pat_nesting(pat: &Pat, depth: u32) -> Result<(), ParseError> {
    let inner = enter(depth, pat.span)?;
    match &pat.kind {
        PatKind::Wildcard
        | PatKind::Var(_)
        | PatKind::IntLit(_)
        | PatKind::FloatLit(_)
        | PatKind::WordLit(_)
        | PatKind::StringLit(_)
        | PatKind::CharLit(_)
        | PatKind::BoolLit(_)
        | PatKind::Unit
        | PatKind::Constructor(_, None) => Ok(()),
        PatKind::Tuple(pats) => pats
            .iter()
            .try_for_each(|pat| check_pat_nesting(pat, inner)),
        PatKind::Record(fields) => fields
            .iter()
            .try_for_each(|f| check_pat_nesting(&f.value, inner)),
        // Desugared to `p1 :: (p2 :: ... :: [])`: element i sits i levels deeper.
        PatKind::List(pats) => (inner..)
            .zip(pats)
            .try_for_each(|(depth, pat)| check_pat_nesting(pat, depth)),
        PatKind::Cons(hd, tl) => {
            check_pat_nesting(hd, inner)?;
            check_pat_nesting(tl, inner)
        }
        PatKind::Constructor(_, Some(p)) | PatKind::As(_, p) | PatKind::Paren(p) => {
            check_pat_nesting(p, inner)
        }
        PatKind::InRange(_, ty) => check_type_nesting(ty, inner),
        PatKind::Ann(p, ty) => {
            check_pat_nesting(p, inner)?;
            check_type_nesting(ty, inner)
        }
    }
}

fn check_type_nesting(ty: &TypeExpr, depth: u32) -> Result<(), ParseError> {
    let inner = enter(depth, ty.span)?;
    match &ty.kind {
        TypeExprKind::IntRange(_) | TypeExprKind::Named(_) | TypeExprKind::Var(_) => Ok(()),
        TypeExprKind::App(_, args) | TypeExprKind::Tuple(args) => args
            .iter()
            .try_for_each(|arg| check_type_nesting(arg, inner)),
        TypeExprKind::Arrow(lhs, rhs) => {
            check_type_nesting(lhs, inner)?;
            check_type_nesting(rhs, inner)
        }
        TypeExprKind::Record(fields) => fields
            .iter()
            .try_for_each(|f| check_type_nesting(&f.value, inner)),
        TypeExprKind::Paren(inner_ty) => check_type_nesting(inner_ty, inner),
    }
}
