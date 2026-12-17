use super::{ParseError, Parser};
use crate::ast::*;
use crate::intern::Symbol;
use crate::span::Span;
use crate::token::TokenKind;

impl Parser {
    pub(super) fn parse_type_expr(&mut self) -> Result<TypeExpr, ParseError> {
        self.nested(Self::parse_arrow_type)
    }

    fn parse_arrow_type(&mut self) -> Result<TypeExpr, ParseError> {
        let mut chain = self.begin_chain(false);
        let mut elems = vec![self.parse_tuple_type()?];
        self.end_operand(&mut chain);
        while self.at(&TokenKind::ThinArrow) {
            self.chain_link(&mut chain)?;
            self.advance();
            elems.push(self.parse_tuple_type()?);
            self.end_operand(&mut chain);
        }
        self.end_chain(chain)?;
        let mut result = elems.pop().unwrap();
        while let Some(lhs) = elems.pop() {
            let span = lhs.span.merge(result.span);
            result = TypeExpr {
                kind: TypeExprKind::Arrow(Box::new(lhs), Box::new(result)),
                span,
            };
        }
        Ok(result)
    }

    fn parse_tuple_type(&mut self) -> Result<TypeExpr, ParseError> {
        let first = self.parse_atom_type()?;
        if matches!(self.peek(), TokenKind::Star) {
            let mut elems = vec![first];
            while self.eat(&TokenKind::Star).is_some() {
                elems.push(self.parse_atom_type()?);
            }
            let span = elems[0].span.merge(elems.last().unwrap().span);
            Ok(TypeExpr {
                kind: TypeExprKind::Tuple(elems),
                span,
            })
        } else {
            Ok(first)
        }
    }

    fn parse_type_args(&mut self) -> Result<Vec<TypeExpr>, ParseError> {
        let mut args = vec![self.parse_type_expr()?];
        while self.eat(&TokenKind::Comma).is_some() {
            args.push(self.parse_type_expr()?);
        }
        Ok(args)
    }

    pub(super) fn parse_type_path(&mut self) -> Result<(Symbol, Span), ParseError> {
        let (first, start) = self.expect_type_name()?;
        if !self.at(&TokenKind::Dot) {
            return Ok((first, start));
        }
        let mut path = self.interner.resolve(first).to_owned();
        let mut end = start;
        while self.eat(&TokenKind::Dot).is_some() {
            let (part, span) = self.expect_type_name()?;
            path.push('.');
            path.push_str(self.interner.resolve(part));
            end = span;
        }
        Ok((self.interner.intern(&path), start.merge(end)))
    }

    fn parse_atom_type(&mut self) -> Result<TypeExpr, ParseError> {
        let start = self.span();
        match self.peek() {
            TokenKind::Ident(_) => {
                let name = self.expect_tyvar(false)?;
                Ok(TypeExpr {
                    kind: TypeExprKind::Var(name),
                    span: start,
                })
            }
            TokenKind::UpperIdent(_) => {
                let (name, mut end) = self.parse_type_path()?;
                let kind = if self.eat(&TokenKind::LParen).is_some() {
                    let args = self.parse_type_args()?;
                    end = self.expect(&TokenKind::RParen, ")")?;
                    TypeExprKind::App(name, args)
                } else {
                    TypeExprKind::Named(name)
                };
                Ok(TypeExpr {
                    kind,
                    span: start.merge(end),
                })
            }
            TokenKind::LParen => {
                self.advance();
                let inner = self.parse_type_expr()?;
                let end = self.expect(&TokenKind::RParen, ")")?;
                Ok(TypeExpr {
                    kind: TypeExprKind::Paren(Box::new(inner)),
                    span: start.merge(end),
                })
            }
            TokenKind::LBrace => {
                let (fields, span) =
                    self.parse_record(TokenKind::Colon, ":", Self::parse_type_expr)?;
                Ok(TypeExpr {
                    kind: TypeExprKind::Record(fields),
                    span,
                })
            }
            _ => Err(self.err("expected type")),
        }
    }
}
