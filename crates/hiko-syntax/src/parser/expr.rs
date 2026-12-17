use super::{Chain, ParseError, Parser};
use crate::ast::*;
use crate::span::Span;
use crate::token::{Template, TemplatePart, TokenKind};

impl Parser {
    fn can_start_app_arg(&self) -> bool {
        matches!(
            self.peek(),
            TokenKind::IntLit(_)
                | TokenKind::FloatLit(_)
                | TokenKind::WordLit(_)
                | TokenKind::StringLit(_)
                | TokenKind::Template(_)
                | TokenKind::CharLit(_)
                | TokenKind::True
                | TokenKind::False
                | TokenKind::Ident(_)
                | TokenKind::UpperIdent(_)
                | TokenKind::Tilde
                | TokenKind::Not
                | TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
        )
    }

    pub(super) fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        let expr = self.nested(Self::parse_expr_inner);
        self.closed = false;
        expr
    }

    fn parse_expr_inner(&mut self) -> Result<Expr, ParseError> {
        let expr = self.parse_pipe()?;
        if self.eat(&TokenKind::Colon).is_some() {
            let ty = self.parse_type_expr()?;
            let span = expr.span.merge(ty.span);
            Ok(Expr {
                kind: ExprKind::Ann(Box::new(expr), ty),
                span,
            })
        } else {
            Ok(expr)
        }
    }

    fn parse_pipe(&mut self) -> Result<Expr, ParseError> {
        self.parse_left_chain(Self::parse_orelse, |token| match token {
            TokenKind::PipeGt => Some(BinOp::Pipe),
            _ => None,
        })
    }

    fn parse_orelse(&mut self) -> Result<Expr, ParseError> {
        self.parse_right_chain(Self::parse_andalso, &TokenKind::Orelse, |lhs, rhs| {
            ExprKind::BinOp(BinOp::Orelse, lhs, rhs)
        })
    }

    fn parse_andalso(&mut self) -> Result<Expr, ParseError> {
        self.parse_right_chain(Self::parse_comp, &TokenKind::Andalso, |lhs, rhs| {
            ExprKind::BinOp(BinOp::Andalso, lhs, rhs)
        })
    }

    fn parse_comp(&mut self) -> Result<Expr, ParseError> {
        let lhs = self.parse_cons()?;
        let op = match self.peek() {
            TokenKind::Eq => Some(BinOp::Eq),
            TokenKind::Ne => Some(BinOp::Ne),
            TokenKind::Lt => Some(BinOp::Lt),
            TokenKind::Gt => Some(BinOp::Gt),
            TokenKind::Le => Some(BinOp::Le),
            TokenKind::Ge => Some(BinOp::Ge),
            _ => None,
        };
        if let Some(op) = op.filter(|_| !self.closed) {
            self.advance();
            let rhs = self.parse_cons()?;
            let span = lhs.span.merge(rhs.span);
            Ok(Expr {
                kind: ExprKind::BinOp(op, Box::new(lhs), Box::new(rhs)),
                span,
            })
        } else {
            Ok(lhs)
        }
    }

    fn parse_cons(&mut self) -> Result<Expr, ParseError> {
        self.parse_right_chain(Self::parse_add, &TokenKind::ColonColon, ExprKind::Cons)
    }

    fn parse_add(&mut self) -> Result<Expr, ParseError> {
        self.parse_left_chain(Self::parse_mul, |token| match token {
            TokenKind::Plus => Some(BinOp::Add),
            TokenKind::Minus => Some(BinOp::Sub),
            TokenKind::Caret => Some(BinOp::ConcatStr),
            _ => None,
        })
    }

    fn parse_mul(&mut self) -> Result<Expr, ParseError> {
        self.parse_left_chain(Self::parse_unary, |token| match token {
            TokenKind::Star => Some(BinOp::Mul),
            TokenKind::Slash => Some(BinOp::Div),
            TokenKind::Mod => Some(BinOp::Mod),
            _ => None,
        })
    }

    /// Parse `operand (op operand)*` into a left-associative tree, where `op`
    /// says which tokens are operators of this precedence level.
    fn parse_left_chain(
        &mut self,
        operand: fn(&mut Self) -> Result<Expr, ParseError>,
        op: fn(&TokenKind) -> Option<BinOp>,
    ) -> Result<Expr, ParseError> {
        let mut chain = self.begin_chain(true);
        let mut lhs = operand(self)?;
        self.end_operand(&mut chain);
        while !self.closed
            && let Some(op) = op(self.peek())
        {
            self.chain_link(&mut chain)?;
            self.advance();
            let rhs = operand(self)?;
            self.end_operand(&mut chain);
            let span = lhs.span.merge(rhs.span);
            lhs = Expr {
                kind: ExprKind::BinOp(op, Box::new(lhs), Box::new(rhs)),
                span,
            };
        }
        self.end_chain(chain)?;
        Ok(lhs)
    }

    /// Parse `operand (sep operand)*` into a right-associative tree whose
    /// nodes are built by `node`.
    fn parse_right_chain(
        &mut self,
        operand: fn(&mut Self) -> Result<Expr, ParseError>,
        sep: &TokenKind,
        node: fn(Box<Expr>, Box<Expr>) -> ExprKind,
    ) -> Result<Expr, ParseError> {
        let mut chain = self.begin_chain(false);
        let mut elems = vec![operand(self)?];
        self.end_operand(&mut chain);
        while !self.closed && self.at(sep) {
            self.chain_link(&mut chain)?;
            self.advance();
            elems.push(operand(self)?);
            self.end_operand(&mut chain);
        }
        self.end_chain(chain)?;
        let mut result = elems.pop().unwrap();
        while let Some(lhs) = elems.pop() {
            let span = lhs.span.merge(result.span);
            result = Expr {
                kind: node(Box::new(lhs), Box::new(result)),
                span,
            };
        }
        Ok(result)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        let wrap: fn(Box<Expr>) -> ExprKind = match self.peek() {
            TokenKind::Tilde => ExprKind::UnaryNeg,
            TokenKind::Not => ExprKind::Not,
            _ => return self.parse_app(),
        };
        let start = self.span();
        self.advance();
        let operand = self.nested(Self::parse_unary)?;
        let span = start.merge(operand.span);
        Ok(Expr {
            kind: wrap(Box::new(operand)),
            span,
        })
    }

    fn parse_app(&mut self) -> Result<Expr, ParseError> {
        let mut chain = self.begin_chain(true);
        let mut lhs = self.parse_postfix_expr()?;
        self.end_operand(&mut chain);
        while !self.closed && self.can_start_app_arg() {
            self.chain_link(&mut chain)?;
            let arg = self.parse_app_arg()?;
            self.end_operand(&mut chain);
            let span = lhs.span.merge(arg.span);
            lhs = Expr {
                kind: ExprKind::App(Box::new(lhs), Box::new(arg)),
                span,
            };
        }
        self.end_chain(chain)?;
        Ok(lhs)
    }

    /// Parse an application argument: an atom, or a unary prefix (~, not) applied to an atom.
    fn parse_app_arg(&mut self) -> Result<Expr, ParseError> {
        let start = self.span();
        if matches!(self.peek(), TokenKind::Tilde) {
            self.advance();
            let operand = self.parse_postfix_expr()?;
            let span = start.merge(operand.span);
            return Ok(Expr {
                kind: ExprKind::UnaryNeg(Box::new(operand)),
                span,
            });
        }
        if matches!(self.peek(), TokenKind::Not) {
            self.advance();
            let operand = self.parse_postfix_expr()?;
            let span = start.merge(operand.span);
            return Ok(Expr {
                kind: ExprKind::Not(Box::new(operand)),
                span,
            });
        }
        self.parse_postfix_expr()
    }

    fn parse_postfix_expr(&mut self) -> Result<Expr, ParseError> {
        // These forms consume a trailing expression, so a dot is part of
        // that tail unless the whole form is parenthesized.
        match self.peek() {
            TokenKind::If => return self.parse_open_ended(Self::parse_if_expr),
            TokenKind::Case => return self.parse_open_ended(Self::parse_case_expr),
            TokenKind::Fn => return self.parse_open_ended(Self::parse_fn_expr),
            TokenKind::Handle => return self.parse_open_ended(Self::parse_handle_expr),
            _ => {}
        }
        let chain = self.begin_chain(true);
        let expr = match self.peek() {
            TokenKind::Let => self.parse_let_expr()?,
            TokenKind::LBrace => {
                let (fields, span) = self.parse_record(TokenKind::Eq, "=", Self::parse_expr)?;
                Expr {
                    kind: ExprKind::Record(fields),
                    span,
                }
            }
            _ => self.parse_atom_expr()?,
        };
        self.parse_projection_chain(expr, chain)
    }

    fn parse_projection_chain(
        &mut self,
        mut expr: Expr,
        mut chain: Chain,
    ) -> Result<Expr, ParseError> {
        self.end_operand(&mut chain);
        while !self.closed && self.eat(&TokenKind::Dot).is_some() {
            self.chain_link(&mut chain)?;
            let (field, label_span) = self.parse_record_label()?;
            let span = expr.span.merge(label_span);
            expr = Expr {
                kind: ExprKind::Project(Box::new(expr), field, label_span),
                span,
            };
        }
        self.end_chain(chain)?;
        Ok(expr)
    }

    /// Lower a template's parts to string literals and `^`. One hole alone
    /// becomes `((name : string) : string)`: the inner annotation reports a
    /// non-string hole at the hole, the outer one carries the template's span.
    fn lower_template(&mut self, parts: Vec<TemplatePart>, span: Span) -> Expr {
        let mut leaves: Vec<Expr> = parts
            .into_iter()
            .map(|part| match part {
                TemplatePart::Text(text, span) => Expr {
                    kind: ExprKind::StringLit(text),
                    span,
                },
                TemplatePart::Hole(name, span) => Expr {
                    kind: ExprKind::Var(self.interner.intern(&name)),
                    span,
                },
            })
            .collect();
        let mut lowered = match leaves.len() {
            0 => Expr {
                kind: ExprKind::StringLit(String::new()),
                span,
            },
            1 if matches!(leaves[0].kind, ExprKind::Var(_)) => {
                let hole = self.as_string(leaves.pop().expect("one leaf"));
                self.as_string(hole)
            }
            n => concat_balanced(&mut leaves.into_iter(), n),
        };
        // Errors about the template's use point at the whole template.
        lowered.span = span;
        lowered
    }

    /// `(expr : string)`, spanned like `expr`.
    fn as_string(&mut self, expr: Expr) -> Expr {
        let string = TypeExpr {
            kind: TypeExprKind::Named(self.interner.intern("String")),
            span: expr.span,
        };
        Expr {
            span: expr.span,
            kind: ExprKind::Ann(Box::new(expr), string),
        }
    }

    fn parse_atom_expr(&mut self) -> Result<Expr, ParseError> {
        let start = self.span();
        match self.peek() {
            TokenKind::IntLit(n) => {
                let n = *n;
                self.advance();
                Ok(Expr {
                    kind: ExprKind::IntLit(n),
                    span: start,
                })
            }
            TokenKind::FloatLit(f) => {
                let f = *f;
                self.advance();
                Ok(Expr {
                    kind: ExprKind::FloatLit(f),
                    span: start,
                })
            }
            TokenKind::WordLit(w) => {
                let w = *w;
                self.advance();
                Ok(Expr {
                    kind: ExprKind::WordLit(w),
                    span: start,
                })
            }
            TokenKind::StringLit(_) => {
                let s = self.take_string_lit();
                Ok(Expr {
                    kind: ExprKind::StringLit(s),
                    span: start,
                })
            }
            TokenKind::Template(_) => {
                let Template { raw, parts } = self.take_template();
                let lowered = Box::new(self.lower_template(parts, start));
                Ok(Expr {
                    kind: ExprKind::Template { raw, lowered },
                    span: start,
                })
            }
            TokenKind::CharLit(c) => {
                let c = *c;
                self.advance();
                Ok(Expr {
                    kind: ExprKind::CharLit(c),
                    span: start,
                })
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::BoolLit(true),
                    span: start,
                })
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::BoolLit(false),
                    span: start,
                })
            }
            TokenKind::Ident(_) => {
                let name = self.take_symbol();
                Ok(Expr {
                    kind: ExprKind::Var(name),
                    span: start,
                })
            }
            TokenKind::UpperIdent(_) => {
                if self.can_start_qualified_path() {
                    let (name, is_constructor, span) = self.parse_qualified_name(true)?;
                    Ok(Expr {
                        kind: if is_constructor {
                            ExprKind::Constructor(name)
                        } else {
                            ExprKind::Var(name)
                        },
                        span,
                    })
                } else {
                    let name = self.take_symbol();
                    Ok(Expr {
                        kind: ExprKind::Constructor(name),
                        span: start,
                    })
                }
            }
            TokenKind::LParen => {
                self.advance();
                if self.eat(&TokenKind::RParen).is_some() {
                    return Ok(Expr {
                        kind: ExprKind::Unit,
                        span: start.merge(self.tokens[self.pos - 1].span),
                    });
                }
                let first = self.parse_expr()?;
                if self.eat(&TokenKind::Comma).is_some() {
                    let mut elems = vec![first];
                    elems.push(self.parse_expr()?);
                    while self.eat(&TokenKind::Comma).is_some() {
                        elems.push(self.parse_expr()?);
                    }
                    let end = self.expect(&TokenKind::RParen, ")")?;
                    let span = start.merge(end);
                    Ok(Expr {
                        kind: ExprKind::Tuple(elems),
                        span,
                    })
                } else {
                    let end = self.expect(&TokenKind::RParen, ")")?;
                    let span = start.merge(end);
                    Ok(Expr {
                        kind: ExprKind::Paren(Box::new(first)),
                        span,
                    })
                }
            }
            TokenKind::LBracket => {
                self.advance();
                if self.eat(&TokenKind::RBracket).is_some() {
                    return Ok(Expr {
                        kind: ExprKind::List(vec![]),
                        span: start.merge(self.tokens[self.pos - 1].span),
                    });
                }
                let mut elems = vec![self.parse_expr()?];
                while self.eat(&TokenKind::Comma).is_some() {
                    elems.push(self.parse_expr()?);
                }
                let end = self.expect(&TokenKind::RBracket, "]")?;
                let span = start.merge(end);
                Ok(Expr {
                    kind: ExprKind::List(elems),
                    span,
                })
            }
            TokenKind::Perform => self.parse_perform_expr(),
            TokenKind::Resume => self.parse_resume_expr(),
            _ => Err(self.err("expected expression")),
        }
    }

    /// Parse an expression that ends in a sub-expression (`fn ... => e`,
    /// `if ... else e`, ...). That tail takes every operator and argument
    /// it can, so anything an enclosing chain could still see was left by a
    /// tail that stopped early, as in `fn x => x : int (2)` or
    /// `if a then b else c < d < e`. Those are errors, as in SML, not an
    /// application of the `fn` or a comparison of the `if`.
    fn parse_open_ended(
        &mut self,
        parse: fn(&mut Self) -> Result<Expr, ParseError>,
    ) -> Result<Expr, ParseError> {
        let expr = parse(self)?;
        self.closed = true;
        Ok(expr)
    }

    fn parse_handle_expr(&mut self) -> Result<Expr, ParseError> {
        let start = self.span();
        self.advance(); // consume `handle`
        let body = self.parse_expr()?;
        self.expect(&TokenKind::With, "with")?;
        self.expect(&TokenKind::Return, "return")?;
        let (return_var, _) = self.expect_ident_or_wildcard()?;
        self.expect(&TokenKind::Arrow, "=>")?;
        let return_body = self.parse_expr()?;
        let mut handlers = Vec::new();
        while self.eat(&TokenKind::Bar).is_some() {
            let hstart = self.span();
            let (effect_name, _) = self.expect_upper_ident()?;
            let (payload_var, _) = self.expect_ident_or_wildcard()?;
            let (cont_var, _) = self.expect_ident_or_wildcard()?;
            self.expect(&TokenKind::Arrow, "=>")?;
            let hbody = self.parse_expr()?;
            let hspan = hstart.merge(hbody.span);
            handlers.push(EffectHandler {
                effect_name,
                payload_var,
                cont_var,
                body: hbody,
                span: hspan,
            });
        }
        let end_span = handlers.last().map(|h| h.span).unwrap_or(return_body.span);
        let span = start.merge(end_span);
        Ok(Expr {
            kind: ExprKind::Handle {
                body: Box::new(body),
                return_var,
                return_body: Box::new(return_body),
                handlers,
            },
            span,
        })
    }

    fn parse_perform_expr(&mut self) -> Result<Expr, ParseError> {
        let start = self.span();
        self.advance(); // consume `perform`
        let (name, _) = self.expect_upper_ident()?;
        let arg = self.parse_postfix_expr()?;
        let span = start.merge(arg.span);
        Ok(Expr {
            kind: ExprKind::Perform(name, Box::new(arg)),
            span,
        })
    }

    fn parse_resume_expr(&mut self) -> Result<Expr, ParseError> {
        let start = self.span();
        self.advance(); // consume `resume`
        let cont = self.parse_postfix_expr()?;
        let arg = self.parse_postfix_expr()?;
        let span = start.merge(arg.span);
        Ok(Expr {
            kind: ExprKind::Resume(Box::new(cont), Box::new(arg)),
            span,
        })
    }

    fn parse_if_expr(&mut self) -> Result<Expr, ParseError> {
        let start = self.span();
        self.advance(); // consume `if`
        let cond = self.parse_expr()?;
        self.expect(&TokenKind::Then, "then")?;
        let then_br = self.parse_expr()?;
        self.expect(&TokenKind::Else, "else")?;
        let else_br = self.parse_expr()?;
        let span = start.merge(else_br.span);
        Ok(Expr {
            kind: ExprKind::If(Box::new(cond), Box::new(then_br), Box::new(else_br)),
            span,
        })
    }

    fn parse_let_expr(&mut self) -> Result<Expr, ParseError> {
        let start = self.span();
        self.advance(); // consume `let`
        let mut decls = Vec::new();
        while !matches!(self.peek(), TokenKind::In | TokenKind::Eof) {
            decls.push(self.parse_decl()?);
        }
        self.expect(&TokenKind::In, "in")?;
        let body = self.parse_expr()?;
        let end = self.expect(&TokenKind::End, "end")?;
        let span = start.merge(end);
        Ok(Expr {
            kind: ExprKind::Let(decls, Box::new(body)),
            span,
        })
    }

    fn parse_case_expr(&mut self) -> Result<Expr, ParseError> {
        let start = self.span();
        self.advance(); // consume `case`
        let scrutinee = self.parse_expr()?;
        self.expect(&TokenKind::Of, "of")?;
        self.eat(&TokenKind::Bar); // optional leading |
        let mut pat = self.parse_pat()?;
        let range_case = self.eat(&TokenKind::In).is_some();
        if range_case {
            let PatKind::Var(binder) = pat.kind else {
                return Err(ParseError {
                    message: "expected a variable before 'in' in a range case".into(),
                    span: pat.span,
                });
            };
            let (name, span) = self.parse_type_path()?;
            pat.kind = PatKind::InRange(
                binder,
                TypeExpr {
                    kind: TypeExprKind::Named(name),
                    span,
                },
            );
            pat.span = pat.span.merge(span);
        }
        let mut branches = Vec::new();
        loop {
            self.expect(&TokenKind::Arrow, "=>")?;
            branches.push((pat, self.parse_expr()?));
            if range_case {
                if branches.len() == 2 {
                    break;
                }
                self.expect(&TokenKind::Bar, "'|' and a range fallback")?;
            } else if self.eat(&TokenKind::Bar).is_none() {
                break;
            }
            pat = self.parse_pat()?;
            if range_case && !matches!(pat.kind, PatKind::Var(_) | PatKind::Wildcard) {
                return Err(ParseError {
                    message: "expected a fallback variable or '_'".into(),
                    span: pat.span,
                });
            }
        }
        let last_span = branches.last().unwrap().1.span;
        let span = start.merge(last_span);
        Ok(Expr {
            kind: ExprKind::Case(Box::new(scrutinee), branches),
            span,
        })
    }

    fn parse_fn_expr(&mut self) -> Result<Expr, ParseError> {
        let start = self.span();
        self.advance(); // consume `fn`
        let pat = self.parse_pat()?;
        self.expect(&TokenKind::Arrow, "=>")?;
        let body = self.parse_expr()?;
        let span = start.merge(body.span);
        Ok(Expr {
            kind: ExprKind::Fn(pat, Box::new(body)),
            span,
        })
    }
}

/// `^` over the next `n` (at least one) leaves as a balanced tree: they are
/// at most `ceil(log2 n)` levels deep, where a left-nested chain would be
/// `n - 1`.
fn concat_balanced(leaves: &mut std::vec::IntoIter<Expr>, n: usize) -> Expr {
    if n == 1 {
        return leaves.next().expect("n leaves");
    }
    let left = concat_balanced(leaves, n / 2);
    let right = concat_balanced(leaves, n - n / 2);
    Expr {
        span: left.span.merge(right.span),
        kind: ExprKind::BinOp(BinOp::ConcatStr, Box::new(left), Box::new(right)),
    }
}
