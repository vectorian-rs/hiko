use std::collections::HashSet;

use hiko_syntax::ast::{Pat, PatKind, TypeExpr, TypeExprKind};
use hiko_syntax::span::Span;

use super::{Annotation, InferCtx, RecordSite, TypeError, WorkConstruct, WorkContext};
use crate::ty::Type;

impl InferCtx {
    // ── Pattern inference ────────────────────────────────────────────

    pub(super) fn infer_pat(
        &mut self,
        pat: &Pat,
    ) -> Result<(Type, Vec<(String, Type)>), TypeError> {
        let (ty, bindings) = self.infer_pat_inner(pat)?;
        // Check for duplicate variable binders
        let mut seen = HashSet::new();
        for (name, _) in &bindings {
            if name != "_" && !seen.insert(name.clone()) {
                return Err(self.err(&format!("duplicate variable in pattern: {name}"), pat.span));
            }
        }
        Ok((ty, bindings))
    }

    fn infer_pat_inner(&mut self, pat: &Pat) -> Result<(Type, Vec<(String, Type)>), TypeError> {
        match &pat.kind {
            PatKind::InRange(..) => Err(self.err("range test requires a two-arm case", pat.span)),
            PatKind::Wildcard => Ok((self.fresh(), vec![])),
            PatKind::Var(sym) => {
                let name = self.interner.resolve(*sym).to_string();
                let ty = self.fresh();
                Ok((ty.clone(), vec![(name, ty)]))
            }
            PatKind::IntLit(_) => Ok((Type::int(), vec![])),
            PatKind::FloatLit(_) => Ok((Type::float(), vec![])),
            PatKind::WordLit(_) => Ok((Type::word(), vec![])),
            PatKind::StringLit(_) => Ok((Type::string(), vec![])),
            PatKind::CharLit(_) => Ok((Type::char(), vec![])),
            PatKind::BoolLit(_) => Ok((Type::bool(), vec![])),
            PatKind::Unit => Ok((Type::unit(), vec![])),

            PatKind::Record(fields) => {
                let mut all_bindings = Vec::new();
                let ty = self.infer_record(fields, pat.span, |this, field| {
                    let (ty, bindings) = this.infer_pat_inner(field)?;
                    all_bindings.extend(bindings);
                    Ok(ty)
                })?;
                Ok((ty, all_bindings))
            }
            PatKind::Tuple(pats) => {
                let mut tys = Vec::new();
                let mut all_bindings = Vec::new();
                for p in pats {
                    let (ty, bindings) = self.infer_pat_inner(p)?;
                    tys.push(ty);
                    all_bindings.extend(bindings);
                }
                Ok((Type::Tuple(tys), all_bindings))
            }
            PatKind::List(pats) => {
                assert!(
                    pats.is_empty(),
                    "non-empty list pattern should be desugared to Cons"
                );
                Ok((Type::list(self.fresh()), vec![]))
            }
            PatKind::Cons(hd, tl) => {
                let (hd_ty, mut bindings) = self.infer_pat_inner(hd)?;
                let (tl_ty, tl_bindings) = self.infer_pat_inner(tl)?;
                bindings.extend(tl_bindings);
                let list_ty = Type::list(hd_ty);
                self.unify(&tl_ty, &list_ty, pat.span)?;
                Ok((list_ty, bindings))
            }

            PatKind::Constructor(sym, payload) => {
                let name = self.interner.resolve(*sym).to_string();
                let scheme = self
                    .visible_constructor(&name)
                    .cloned()
                    .ok_or_else(|| self.err(&format!("unknown constructor: {name}"), pat.span))?;
                let con_ty = self.instantiate(&scheme);
                match payload {
                    None => Ok((con_ty, vec![])),
                    Some(payload_pat) => {
                        let result = self.fresh();
                        let (payload_ty, bindings) = self.infer_pat_inner(payload_pat)?;
                        let expected = Type::arrow(payload_ty, result.clone());
                        self.unify(&con_ty, &expected, pat.span)?;
                        Ok((result, bindings))
                    }
                }
            }

            PatKind::Ann(p, ty_expr) => {
                let (pat_ty, bindings) = self.infer_pat_inner(p)?;
                let declared = self.resolve_type_expr(ty_expr, &mut Annotation::default())?;
                self.unify_record_sites(
                    &pat_ty,
                    &declared,
                    pat.span,
                    Some(RecordSite::Pat(p)),
                    Some(RecordSite::Type(ty_expr)),
                )?;
                Ok((declared, bindings))
            }
            PatKind::As(sym, p) => {
                let name = self.interner.resolve(*sym).to_string();
                let (pat_ty, mut bindings) = self.infer_pat_inner(p)?;
                bindings.push((name, pat_ty.clone()));
                Ok((pat_ty, bindings))
            }
            PatKind::Paren(p) => self.infer_pat_inner(p),
        }
    }

    pub(super) fn charge_pattern_copy(&self, pat: &Pat, span: Span) -> Result<(), TypeError> {
        let context = WorkContext {
            construct: WorkConstruct::Pattern,
            span,
        };
        self.charge_at(context, 1)?;
        match &pat.kind {
            PatKind::StringLit(s) => self.charge_at(context, s.len())?,
            PatKind::InRange(_, target) => self.charge_type_expr_copy(target, context)?,
            PatKind::Record(fields) => {
                self.charge_at(context, fields.len())?;
                for field in fields {
                    self.charge_pattern_copy(&field.value, span)?;
                }
            }
            PatKind::Tuple(ps) | PatKind::List(ps) => {
                self.charge_at(context, ps.len())?;
                for p in ps {
                    self.charge_pattern_copy(p, span)?;
                }
            }
            PatKind::Cons(a, b) => {
                self.charge_pattern_copy(a, span)?;
                self.charge_pattern_copy(b, span)?;
            }
            PatKind::Constructor(_, Some(p)) | PatKind::As(_, p) | PatKind::Paren(p) => {
                self.charge_pattern_copy(p, span)?
            }
            PatKind::Ann(p, ty) => {
                self.charge_pattern_copy(p, span)?;
                self.charge_type_expr_copy(ty, context)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn charge_type_expr_copy(&self, ty: &TypeExpr, context: WorkContext) -> Result<(), TypeError> {
        self.charge_at(context, 1)?;
        match &ty.kind {
            TypeExprKind::Record(fields) => {
                self.charge_at(context, fields.len())?;
                for field in fields {
                    self.charge_type_expr_copy(&field.value, context)?;
                }
            }
            TypeExprKind::App(_, ts) | TypeExprKind::Tuple(ts) => {
                self.charge_at(context, ts.len())?;
                for t in ts {
                    self.charge_type_expr_copy(t, context)?;
                }
            }
            TypeExprKind::Arrow(a, b) => {
                self.charge_type_expr_copy(a, context)?;
                self.charge_type_expr_copy(b, context)?;
            }
            TypeExprKind::Paren(t) => self.charge_type_expr_copy(t, context)?,
            _ => {}
        }
        Ok(())
    }
}
