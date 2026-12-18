use super::{ParseError, Parser};
use crate::ast::*;
use crate::intern::Symbol;
use crate::span::Span;
use crate::token::TokenKind;
use std::collections::HashSet;

impl Parser {
    fn parse_import_selector(&mut self) -> Result<ImportSelector, ParseError> {
        if self.eat(&TokenKind::Type).is_some() {
            let (name, span) = self.expect_type_name()?;
            Ok(ImportSelector::Type(name, span))
        } else if matches!(self.peek(), TokenKind::Ident(_) | TokenKind::UpperIdent(_)) {
            let span = self.span();
            Ok(ImportSelector::Value(self.take_symbol(), span))
        } else {
            Err(self.err("expected exposed import name"))
        }
    }

    fn expect_import_package_name(&mut self) -> Result<(Symbol, Span), ParseError> {
        match self.peek() {
            TokenKind::UpperIdent(_) => {
                let span = self.span();
                Ok((self.take_symbol(), span))
            }
            TokenKind::Ident(name) if name.starts_with("__") => {
                let span = self.span();
                Ok((self.take_symbol(), span))
            }
            _ => Err(self.err("expected package name")),
        }
    }

    /// Parse a declaration in any position. `signature` and `structure` are
    /// handled by `parse_program` because modules are a single top-level
    /// layer; desugaring has no representation for nested ones.
    pub(super) fn parse_decl(&mut self) -> Result<Decl, ParseError> {
        match self.peek() {
            TokenKind::Val => self.parse_val_decl(),
            TokenKind::Fun => self.parse_fun_decl(),
            TokenKind::Datatype => self.parse_datatype_decl(),
            TokenKind::Type => self.parse_type_alias_decl(),
            TokenKind::Local => self.nested(Self::parse_local_decl),
            TokenKind::Import => self.parse_import_decl(),
            TokenKind::Use => self.parse_use_decl(),
            TokenKind::Signature | TokenKind::Structure => Err(self.err(
                "signature and structure declarations are only allowed at top level",
            )),
            TokenKind::Effect => self.parse_effect_decl(),
            _ => {
                Err(self
                    .err("expected declaration (val, fun, datatype, type, local, import, signature, structure, or effect)"))
            }
        }
    }

    fn parse_val_decl(&mut self) -> Result<Decl, ParseError> {
        let start = self.span();
        self.advance(); // consume `val`

        if self.eat(&TokenKind::Rec).is_some() {
            let (name, _) = self.expect_ident()?;
            self.expect(&TokenKind::Eq, "=")?;
            if !matches!(self.peek(), TokenKind::Fn) {
                return Err(self.err("val rec requires fn on the right-hand side"));
            }
            let body = self.parse_expr()?;
            let span = start.merge(body.span);
            return Ok(Decl {
                kind: DeclKind::ValRec(name, body),
                span,
            });
        }

        let pat = self.parse_pat()?;
        self.expect(&TokenKind::Eq, "=")?;
        let body = self.parse_expr()?;
        let span = start.merge(body.span);
        Ok(Decl {
            kind: DeclKind::Val(pat, body),
            span,
        })
    }

    fn parse_fun_decl(&mut self) -> Result<Decl, ParseError> {
        let start = self.span();
        self.advance(); // consume `fun`

        let mut bindings = Vec::new();
        loop {
            bindings.push(self.parse_fun_binding()?);
            if self.eat(&TokenKind::And).is_none() {
                break;
            }
        }
        let span = start.merge(bindings.last().unwrap().span);
        Ok(Decl {
            kind: DeclKind::Fun(bindings),
            span,
        })
    }

    fn parse_fun_binding(&mut self) -> Result<FunBinding, ParseError> {
        let (name, name_span) = self.expect_ident()?;
        let mut clauses: Vec<FunClause> = Vec::new();

        loop {
            let clause_start = self.span();
            let mut pats = Vec::new();
            while self.can_start_atom_pat() {
                pats.push(self.parse_atom_pat()?);
            }
            if pats.is_empty() {
                return Err(self.err("expected at least one parameter pattern"));
            }
            // Desugaring matches all clauses against one tuple of arguments.
            if let Some(first) = clauses.first()
                && first.pats.len() != pats.len()
            {
                return Err(ParseError {
                    message: format!(
                        "clauses of '{}' take different numbers of arguments: {} and {}",
                        self.interner.resolve(name),
                        first.pats.len(),
                        pats.len()
                    ),
                    span: clause_start.merge(pats.last().unwrap().span),
                });
            }
            self.expect(&TokenKind::Eq, "=")?;
            let body = self.parse_expr()?;
            let clause_span = clause_start.merge(body.span);
            clauses.push(FunClause {
                pats,
                body,
                span: clause_span,
            });

            // Check for another clause: | name ...
            if matches!(self.peek(), TokenKind::Bar) {
                self.advance(); // consume |
                // Expect the same function name
                let (next_name, _) = self.expect_ident()?;
                if next_name != name {
                    return Err(self.err(&format!(
                        "clausal function name mismatch: expected '{}', found '{}'",
                        self.interner.resolve(name),
                        self.interner.resolve(next_name),
                    )));
                }
            } else {
                break;
            }
        }

        let span = name_span.merge(clauses.last().unwrap().span);
        Ok(FunBinding {
            name,
            clauses,
            span,
        })
    }

    fn parse_datatype_decl(&mut self) -> Result<Decl, ParseError> {
        let start = self.span();
        self.advance(); // consume `datatype`

        let (name, tyvars, _) = self.parse_type_head()?;
        self.expect(&TokenKind::Eq, "=")?;

        self.eat(&TokenKind::Bar); // optional leading |
        let mut constructors = Vec::new();
        loop {
            let con_start = self.span();
            let (con_name, _) = self.expect_upper_ident()?;
            let payload = if self.eat(&TokenKind::Of).is_some() {
                Some(self.parse_type_expr()?)
            } else {
                None
            };
            let con_span = if let Some(ref ty) = payload {
                con_start.merge(ty.span)
            } else {
                con_start
            };
            constructors.push(ConDecl {
                name: con_name,
                payload,
                span: con_span,
            });
            if self.eat(&TokenKind::Bar).is_none() {
                break;
            }
        }

        let span = start.merge(constructors.last().unwrap().span);
        Ok(Decl {
            kind: DeclKind::Datatype(DatatypeDecl {
                tyvars,
                name,
                constructors,
                span,
            }),
            span,
        })
    }

    fn parse_type_alias_decl(&mut self) -> Result<Decl, ParseError> {
        let start = self.span();
        self.advance(); // consume `type`
        let (name, tyvars, _) = self.parse_type_head()?;
        self.expect(&TokenKind::Eq, "=")?;
        let mut ty = self.parse_type_expr()?;
        if matches!(self.peek(), TokenKind::Ident(s) if s == "range") {
            if !tyvars.is_empty()
                || !matches!(ty.kind, TypeExprKind::Named(n) if self.interner.resolve(n) == "Int")
            {
                return Err(self
                    .err("expected a nullary alias of the form 'type Name = Int range lo .. hi'"));
            }
            self.advance();
            let lo = self.parse_int_bound()?;
            let dot = self.expect(&TokenKind::Dot, "'..'")?;
            if dot.end != self.span().start {
                return Err(self.err("expected contiguous '..' between range bounds"));
            }
            self.expect(&TokenKind::Dot, "second '.' in '..'")?;
            let hi = self.parse_int_bound()?;
            if lo.value > hi.value {
                return Err(ParseError {
                    message: "upper bound must be at least the lower bound".into(),
                    span: hi.span,
                });
            }
            ty.span = ty.span.merge(hi.span);
            ty.kind = TypeExprKind::IntRange(Box::new([lo, hi]));
        }
        let span = start.merge(ty.span);
        Ok(Decl {
            kind: DeclKind::TypeAlias(TypeAliasDecl {
                tyvars,
                name,
                ty,
                span,
            }),
            span,
        })
    }

    fn parse_int_bound(&mut self) -> Result<IntBound, ParseError> {
        let start = self.span();
        let value = if matches!(self.peek(), TokenKind::UpperIdent(s) if s == "Int") {
            self.advance();
            self.expect(&TokenKind::Dot, "'.'")?;
            match self.peek() {
                TokenKind::Ident(s) if s == "min" => i64::MIN,
                TokenKind::Ident(s) if s == "max" => i64::MAX,
                _ => return Err(self.err("expected Int.min or Int.max")),
            }
        } else {
            let negative = self.eat(&TokenKind::Tilde).is_some();
            let TokenKind::IntLit(n) = *self.peek() else {
                return Err(self.err("expected an integer bound, Int.min or Int.max"));
            };
            if negative { -n } else { n }
        };
        let span = start.merge(self.span());
        self.advance();
        Ok(IntBound { value, span })
    }

    fn parse_local_decl(&mut self) -> Result<Decl, ParseError> {
        let start = self.span();
        self.advance(); // consume `local`
        let mut locals = Vec::new();
        while !matches!(self.peek(), TokenKind::In | TokenKind::Eof) {
            locals.push(self.parse_decl()?);
        }
        self.expect(&TokenKind::In, "in")?;
        let mut body = Vec::new();
        while !matches!(self.peek(), TokenKind::End | TokenKind::Eof) {
            body.push(self.parse_decl()?);
        }
        let end_span = self.expect(&TokenKind::End, "end")?;
        let span = start.merge(end_span);
        Ok(Decl {
            kind: DeclKind::Local(locals, body),
            span,
        })
    }

    fn parse_use_decl(&mut self) -> Result<Decl, ParseError> {
        Err(self.err("use was removed; use import Proj.<Module> for local modules under src/"))
    }

    fn parse_import_decl(&mut self) -> Result<Decl, ParseError> {
        let start = self.span();
        self.advance(); // consume `import`
        let (package, _) = self.expect_import_package_name()?;
        self.expect(&TokenKind::Dot, ".")?;
        let (module, mut end) = self.expect_upper_ident()?;
        let mut full = format!(
            "{}.{}",
            self.interner.resolve(package),
            self.interner.resolve(module)
        );
        while matches!(self.peek(), TokenKind::Dot) {
            self.advance(); // consume `.`
            let (segment, segment_end) = self.expect_upper_ident()?;
            full.push('.');
            full.push_str(self.interner.resolve(segment));
            end = segment_end;
        }
        let name = self.interner.intern(&full);

        // Check for optional (Name1, Name2, ...) exposure list
        if matches!(self.peek(), TokenKind::LParen) {
            self.advance(); // consume `(`
            let mut names = Vec::new();
            if matches!(self.peek(), TokenKind::RParen) {
                return Err(self.err("import exposure list cannot be empty"));
            }
            names.push(self.parse_import_selector()?);
            while self.eat(&TokenKind::Comma).is_some() {
                names.push(self.parse_import_selector()?);
            }
            end = self.expect(&TokenKind::RParen, ")")?;
            return Ok(Decl {
                kind: DeclKind::ImportWithNames(name, names),
                span: start.merge(end),
            });
        }

        Ok(Decl {
            kind: DeclKind::Import(name),
            span: start.merge(end),
        })
    }

    pub(super) fn parse_signature_decl(&mut self) -> Result<Decl, ParseError> {
        let start = self.span();
        self.advance(); // consume `signature`
        let (name, _) = self.expect_upper_ident()?;
        self.expect(&TokenKind::Eq, "=")?;
        self.expect(&TokenKind::Sig, "sig")?;
        let mut specs = Vec::new();
        while !matches!(self.peek(), TokenKind::End | TokenKind::Eof) {
            specs.push(self.parse_signature_spec()?);
        }
        let end = self.expect(&TokenKind::End, "end")?;
        Ok(Decl {
            kind: DeclKind::Signature(SignatureDecl {
                name,
                specs,
                span: start.merge(end),
            }),
            span: start.merge(end),
        })
    }

    fn parse_signature_spec(&mut self) -> Result<SignatureSpec, ParseError> {
        let start = self.span();
        match self.peek() {
            TokenKind::Type => {
                self.advance();
                let (name, tyvars, end) = self.parse_type_head()?;
                Ok(SignatureSpec::Type {
                    tyvars,
                    name,
                    span: start.merge(end),
                })
            }
            TokenKind::Val => {
                self.advance();
                let (name, _) = self.expect_ident()?;
                self.expect(&TokenKind::Colon, ":")?;
                let ty = self.parse_type_expr()?;
                Ok(SignatureSpec::Val {
                    name,
                    span: start.merge(ty.span),
                    ty,
                })
            }
            _ => Err(self.err("expected signature spec (type or val)")),
        }
    }

    pub(super) fn parse_structure_decl(&mut self) -> Result<Decl, ParseError> {
        let start = self.span();
        self.advance(); // consume `structure`
        let (name, _) = self.expect_upper_ident()?;
        let (signature, opaque) = if self.eat(&TokenKind::ColonGt).is_some() {
            (Some(self.expect_upper_ident()?.0), true)
        } else if self.eat(&TokenKind::Colon).is_some() {
            (Some(self.expect_upper_ident()?.0), false)
        } else {
            (None, false)
        };
        self.expect(&TokenKind::Eq, "=")?;
        self.expect(&TokenKind::Struct, "struct")?;
        let mut decls = Vec::new();
        while !matches!(self.peek(), TokenKind::End | TokenKind::Eof) {
            decls.push(self.parse_decl()?);
        }
        let end = self.expect(&TokenKind::End, "end")?;
        Ok(Decl {
            kind: DeclKind::Structure {
                name,
                signature,
                opaque,
                decls,
            },
            span: start.merge(end),
        })
    }

    fn parse_effect_decl(&mut self) -> Result<Decl, ParseError> {
        let start = self.span();
        self.advance(); // consume `effect`
        let (name, end) = self.expect_upper_ident()?;
        let payload = if self.eat(&TokenKind::Of).is_some() {
            Some(self.parse_type_expr()?)
        } else {
            None
        };
        let span = start.merge(payload.as_ref().map_or(end, |t| t.span));
        Ok(Decl {
            kind: DeclKind::Effect(name, payload),
            span,
        })
    }

    fn parse_type_head(&mut self) -> Result<(Symbol, Vec<Symbol>, Span), ParseError> {
        let (name, start) = self.expect_type_name()?;
        if self.eat(&TokenKind::LParen).is_none() {
            return Ok((name, Vec::new(), start));
        }
        let mut vars = vec![self.expect_tyvar(true)?];
        let mut seen = HashSet::from([vars[0]]);
        while self.eat(&TokenKind::Comma).is_some() {
            let span = self.span();
            let var = self.expect_tyvar(true)?;
            if !seen.insert(var) {
                return Err(ParseError {
                    message: format!("duplicate type parameter '{}'", self.interner.resolve(var)),
                    span,
                });
            }
            vars.push(var);
        }
        let end = self.expect(&TokenKind::RParen, ")")?;
        Ok((name, vars, start.merge(end)))
    }
}
