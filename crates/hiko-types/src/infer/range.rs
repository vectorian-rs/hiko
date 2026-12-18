//! Directional checks at known targets. Never change a substitution or a
//! scheme to widen a value: adjust the local argument type, then unify exactly.
use hiko_syntax::ast::{Expr, ExprKind, Pat, TypeExpr, record_order};
use hiko_syntax::span::Span;

use super::{Annotation, InferCtx, TypeError, WorkConstruct, WorkContext, record_sort_work};
use crate::ty::Type;

impl InferCtx {
    pub(super) fn fit_expr(
        &self,
        expr: &Expr,
        actual: &mut Type,
        expected: &Type,
    ) -> Result<(), TypeError> {
        let expected = self.type_head(expected, expr.span)?;
        let context = WorkContext {
            construct: WorkConstruct::Inference,
            span: expr.span,
        };
        match (&expr.kind, expected) {
            (_, Type::Var(_)) => return Ok(()),
            (ExprKind::Paren(inner), _) => return self.fit_expr(inner, actual, expected),
            (ExprKind::Tuple(items), Type::Tuple(targets)) if items.len() == targets.len() => {
                if let Type::Tuple(types) = actual {
                    self.charge_at(context, items.len())?;
                    for ((item, ty), target) in items.iter().zip(types).zip(targets) {
                        self.fit_expr(item, ty, target)?;
                    }
                }
            }
            (ExprKind::Record(fields), Type::Record(targets)) if fields.len() == targets.len() => {
                if let Type::Record(types) = actual {
                    self.charge_at(context, record_sort_work(fields, &self.interner))?;
                    // Leave shape mismatches to the existing label diagnostic.
                    if types.iter().zip(targets).all(|(a, b)| a.0 == b.0) {
                        for ((i, (_, ty)), (_, target)) in record_order(fields, &self.interner)
                            .into_iter()
                            .zip(types)
                            .zip(targets)
                        {
                            self.fit_expr(&fields[i].value, ty, target)?;
                        }
                    }
                }
            }
            (_, Type::Con(name)) if name == "Int" => {
                if matches!(self.type_head(actual, expr.span)?, Type::Range(_)) {
                    *actual = Type::int();
                }
            }
            (_, Type::Range(target)) => {
                let source = self.type_head(actual, expr.span)?;
                let fits = match source {
                    Type::Range(range) => target.includes(range),
                    Type::Con(name) if name == "Int" => {
                        signed_literal(expr).is_some_and(|n| target.contains(n))
                    }
                    _ => return Ok(()),
                };
                if !fits {
                    let (lo, hi) = target.bounds();
                    let value =
                        signed_literal(expr).map_or_else(|| source.to_string(), signed_decimal);
                    let (lo, hi) = (signed_decimal(lo), signed_decimal(hi));
                    return Err(self.err(
                        &format!("{value} does not fit {expected} ({lo} .. {hi})"),
                        expr.span,
                    ));
                }
                *actual = expected.clone();
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn range_target(
        &mut self,
        input: &Type,
        target: &TypeExpr,
        pat: &Pat,
        input_span: Span,
    ) -> Result<Type, TypeError> {
        let ty = self.resolve_type_expr(target, &mut Annotation::default())?;
        let Type::Range(range) = &ty else {
            return Err(self.err("expected a constrained integer range", target.span));
        };
        if !matches!(self.type_head(input, input_span)?, Type::Range(_)) {
            self.unify(&Type::int(), input, input_span)?;
        }
        self.codegen.range_checks.insert(pat.span, range.bounds());
        Ok(ty)
    }
}

fn signed_decimal(n: i64) -> String {
    if n < 0 {
        format!("~{}", n.unsigned_abs())
    } else {
        n.to_string()
    }
}

fn signed_literal(expr: &Expr) -> Option<i64> {
    match &expr.kind {
        ExprKind::IntLit(n) => Some(*n),
        ExprKind::UnaryNeg(inner) => match inner.kind {
            ExprKind::IntLit(n) => n.checked_neg(),
            _ => None,
        },
        _ => None,
    }
}
