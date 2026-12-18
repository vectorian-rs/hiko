use super::{ParseError, Parser};
use crate::ast::*;
use crate::intern::Symbol;
use crate::span::Span;
use crate::token::TokenKind;

impl Parser {
    pub(super) fn can_start_atom_pat(&self) -> bool {
        matches!(
            self.peek(),
            TokenKind::Underscore
                | TokenKind::IntLit(_)
                | TokenKind::FloatLit(_)
                | TokenKind::WordLit(_)
                | TokenKind::StringLit(_)
                | TokenKind::CharLit(_)
                | TokenKind::True
                | TokenKind::False
                | TokenKind::Ident(_)
                | TokenKind::UpperIdent(_)
                | TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::Tilde
        )
    }

    pub(super) fn parse_pat(&mut self) -> Result<Pat, ParseError> {
        self.nested(Self::parse_pat_inner_dispatch)
    }

    fn parse_pat_inner_dispatch(&mut self) -> Result<Pat, ParseError> {
        let pat = self.parse_as_pat()?;
        if self.eat(&TokenKind::Colon).is_some() {
            let ty = self.parse_type_expr()?;
            let span = pat.span.merge(ty.span);
            Ok(Pat {
                kind: PatKind::Ann(Box::new(pat), ty),
                span,
            })
        } else {
            Ok(pat)
        }
    }

    fn parse_as_pat(&mut self) -> Result<Pat, ParseError> {
        // Collect `ident as ident as ... as pat` iteratively
        let mut names: Vec<(Symbol, Span)> = Vec::new();
        let mut chain = self.begin_chain(false);
        while matches!(self.peek(), TokenKind::Ident(_))
            && self.pos + 1 < self.tokens.len()
            && matches!(self.tokens[self.pos + 1].kind, TokenKind::As)
        {
            self.chain_link(&mut chain)?;
            let start = self.span();
            let name = self.take_symbol(); // consume ident
            self.advance(); // consume `as`
            names.push((name, start));
        }
        let mut result = self.parse_cons_pat()?;
        self.end_operand(&mut chain);
        self.end_chain(chain)?;
        while let Some((name, start)) = names.pop() {
            let span = start.merge(result.span);
            result = Pat {
                kind: PatKind::As(name, Box::new(result)),
                span,
            };
        }
        Ok(result)
    }

    fn parse_cons_pat(&mut self) -> Result<Pat, ParseError> {
        let mut chain = self.begin_chain(false);
        let mut elems = vec![self.parse_app_pat()?];
        self.end_operand(&mut chain);
        while self.at(&TokenKind::ColonColon) {
            self.chain_link(&mut chain)?;
            self.advance();
            elems.push(self.parse_app_pat()?);
            self.end_operand(&mut chain);
        }
        self.end_chain(chain)?;
        let mut result = elems.pop().unwrap();
        while let Some(lhs) = elems.pop() {
            let span = lhs.span.merge(result.span);
            result = Pat {
                kind: PatKind::Cons(Box::new(lhs), Box::new(result)),
                span,
            };
        }
        Ok(result)
    }

    fn parse_app_pat(&mut self) -> Result<Pat, ParseError> {
        if self.can_start_qualified_path() {
            let (name, is_constructor, span) = self.parse_qualified_symbol()?;
            if !is_constructor {
                return Err(self.err("pattern qualified name must end in a constructor"));
            }
            if self.can_start_atom_pat() {
                let payload = self.parse_atom_pat()?;
                let payload_span = payload.span;
                Ok(Pat {
                    kind: PatKind::Constructor(name, Some(Box::new(payload))),
                    span: span.merge(payload_span),
                })
            } else {
                Ok(Pat {
                    kind: PatKind::Constructor(name, None),
                    span,
                })
            }
        } else if matches!(self.peek(), TokenKind::UpperIdent(_)) {
            let start = self.span();
            let name = self.take_symbol();
            if self.can_start_atom_pat() {
                let payload = self.parse_atom_pat()?;
                let span = start.merge(payload.span);
                Ok(Pat {
                    kind: PatKind::Constructor(name, Some(Box::new(payload))),
                    span,
                })
            } else {
                Ok(Pat {
                    kind: PatKind::Constructor(name, None),
                    span: start,
                })
            }
        } else {
            self.parse_atom_pat()
        }
    }

    pub(super) fn parse_atom_pat(&mut self) -> Result<Pat, ParseError> {
        if self.can_start_qualified_path() {
            let (name, is_constructor, span) = self.parse_qualified_symbol()?;
            if !is_constructor {
                return Err(self.err("pattern qualified name must end in a constructor"));
            }
            return Ok(Pat {
                kind: PatKind::Constructor(name, None),
                span,
            });
        }

        let start = self.span();
        match self.peek() {
            TokenKind::Underscore => {
                self.advance();
                Ok(Pat {
                    kind: PatKind::Wildcard,
                    span: start,
                })
            }
            TokenKind::Ident(_) => {
                let name = self.take_symbol();
                Ok(Pat {
                    kind: PatKind::Var(name),
                    span: start,
                })
            }
            TokenKind::UpperIdent(_) => {
                let name = self.take_symbol();
                Ok(Pat {
                    kind: PatKind::Constructor(name, None),
                    span: start,
                })
            }
            TokenKind::IntLit(n) => {
                let n = *n;
                self.advance();
                Ok(Pat {
                    kind: PatKind::IntLit(n),
                    span: start,
                })
            }
            TokenKind::FloatLit(f) => {
                let f = *f;
                self.advance();
                Ok(Pat {
                    kind: PatKind::FloatLit(f),
                    span: start,
                })
            }
            TokenKind::WordLit(w) => {
                let w = *w;
                self.advance();
                Ok(Pat {
                    kind: PatKind::WordLit(w),
                    span: start,
                })
            }
            TokenKind::StringLit(_) => {
                let s = self.take_string_lit();
                Ok(Pat {
                    kind: PatKind::StringLit(s),
                    span: start,
                })
            }
            TokenKind::CharLit(c) => {
                let c = *c;
                self.advance();
                Ok(Pat {
                    kind: PatKind::CharLit(c),
                    span: start,
                })
            }
            TokenKind::True => {
                self.advance();
                Ok(Pat {
                    kind: PatKind::BoolLit(true),
                    span: start,
                })
            }
            TokenKind::False => {
                self.advance();
                Ok(Pat {
                    kind: PatKind::BoolLit(false),
                    span: start,
                })
            }
            TokenKind::Tilde => {
                self.advance();
                match self.peek() {
                    TokenKind::IntLit(n) => {
                        let n = *n;
                        let end = self.span();
                        self.advance();
                        Ok(Pat {
                            kind: PatKind::IntLit(-n),
                            span: start.merge(end),
                        })
                    }
                    TokenKind::FloatLit(f) => {
                        let f = *f;
                        let end = self.span();
                        self.advance();
                        Ok(Pat {
                            kind: PatKind::FloatLit(-f),
                            span: start.merge(end),
                        })
                    }
                    _ => Err(self.err("expected number after ~ in pattern")),
                }
            }
            TokenKind::LParen => {
                self.advance();
                if self.eat(&TokenKind::RParen).is_some() {
                    return Ok(Pat {
                        kind: PatKind::Unit,
                        span: start.merge(self.tokens[self.pos - 1].span),
                    });
                }
                let first = self.parse_pat()?;
                if self.eat(&TokenKind::Comma).is_some() {
                    let mut elems = vec![first];
                    elems.push(self.parse_pat()?);
                    while self.eat(&TokenKind::Comma).is_some() {
                        elems.push(self.parse_pat()?);
                    }
                    let end = self.expect(&TokenKind::RParen, ")")?;
                    let span = start.merge(end);
                    Ok(Pat {
                        kind: PatKind::Tuple(elems),
                        span,
                    })
                } else {
                    let end = self.expect(&TokenKind::RParen, ")")?;
                    let span = start.merge(end);
                    Ok(Pat {
                        kind: PatKind::Paren(Box::new(first)),
                        span,
                    })
                }
            }
            TokenKind::LBracket => {
                self.advance();
                if self.eat(&TokenKind::RBracket).is_some() {
                    return Ok(Pat {
                        kind: PatKind::List(vec![]),
                        span: start.merge(self.tokens[self.pos - 1].span),
                    });
                }
                // Desugared to one `::` per element, so each comma is a link.
                let mut chain = self.begin_chain(false);
                let mut elems = vec![self.parse_pat()?];
                self.end_operand(&mut chain);
                while self.at(&TokenKind::Comma) {
                    self.chain_link(&mut chain)?;
                    self.advance();
                    elems.push(self.parse_pat()?);
                    self.end_operand(&mut chain);
                }
                self.end_chain(chain)?;
                let end = self.expect(&TokenKind::RBracket, "]")?;
                let span = start.merge(end);
                Ok(Pat {
                    kind: PatKind::List(elems),
                    span,
                })
            }
            TokenKind::LBrace => {
                let (fields, span) = self.parse_record(TokenKind::Eq, "=", Self::parse_pat)?;
                Ok(Pat {
                    kind: PatKind::Record(fields),
                    span,
                })
            }
            _ => Err(self.err("expected pattern")),
        }
    }
}
