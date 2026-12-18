use hiko_syntax::ast::{BinOp, Expr, ExprKind, Pat, PatKind};
use hiko_syntax::intern::Symbol;
use hiko_syntax::span::Span;

use super::overload::Overload;
use super::{
    Annotation, InferCtx, RecordSite, TypeError, WorkConstruct, WorkContext, unbound_message,
};
use crate::ty::{Scheme, Type};

impl InferCtx {
    // ── Expression inference ─────────────────────────────────────────

    fn infer_projection(
        &mut self,
        receiver: &Expr,
        label: Symbol,
        label_span: Span,
        span: Span,
    ) -> Result<Type, TypeError> {
        let inferred = self.infer_expr(receiver)?;
        // Follow links without copying all the fields just to select one.
        let ty = self.type_head(&inferred, receiver.span)?;
        let name = self.interner.resolve(label);
        let Type::Record(fields) = ty else {
            return Err(match ty {
                Type::Var(_) => self.err("cannot infer record shape; annotate the receiver with its complete record type", receiver.span),
                _ => self.err("field projection requires a record", receiver.span),
            });
        };
        let context = WorkContext {
            construct: WorkConstruct::Inference,
            span: label_span,
        };
        // A comparison inspects at most the bytes of the requested label.
        self.charge_at(
            context,
            (1 + name.len()).saturating_mul(fields.len().checked_ilog2().unwrap_or(0) as usize + 2),
        )?;
        let slot = fields
            .binary_search_by(|(field, _)| field.as_str().cmp(name))
            .map_err(|_| self.err(&format!("unknown record field '{name}'"), label_span))?;
        let projected = self.copy_type(&fields[slot].1, context)?;
        self.codegen.projection_slots.insert(span, slot);
        Ok(projected)
    }

    pub(super) fn infer_expr(&mut self, expr: &Expr) -> Result<Type, TypeError> {
        match &expr.kind {
            ExprKind::IntLit(_) | ExprKind::FoldedInt(_) => Ok(Type::int()),
            ExprKind::FloatLit(_) => Ok(Type::float()),
            ExprKind::WordLit(_) => Ok(Type::word()),
            ExprKind::StringLit(_) => Ok(Type::string()),
            ExprKind::CharLit(_) => Ok(Type::char()),
            ExprKind::BoolLit(_) => Ok(Type::bool()),
            ExprKind::Unit => Ok(Type::unit()),

            ExprKind::Var(sym) => {
                let name = self.interner.resolve(*sym);
                if let Some(scheme) = self.lookup(name) {
                    let ty = self.apply(&scheme.ty);
                    let vars = scheme.vars.clone();
                    Ok(self.instantiate_applied(ty, &vars))
                } else {
                    Err(self.err(&unbound_message(name), expr.span))
                }
            }
            ExprKind::Constructor(sym) => {
                let name = self.interner.resolve(*sym);
                if let Some(scheme) = self.visible_constructor(name) {
                    let ty = self.apply(&scheme.ty);
                    let vars = scheme.vars.clone();
                    Ok(self.instantiate_applied(ty, &vars))
                } else {
                    Err(self.err(&format!("unknown constructor: {name}"), expr.span))
                }
            }

            ExprKind::Record(fields) => self.infer_record(fields, expr.span, Self::infer_expr),
            ExprKind::Project(receiver, label, label_span) => {
                self.infer_projection(receiver, *label, *label_span, expr.span)
            }
            ExprKind::Tuple(elems) => {
                let tys: Vec<Type> = elems
                    .iter()
                    .map(|e| self.infer_expr(e))
                    .collect::<Result<_, _>>()?;
                Ok(Type::Tuple(tys))
            }
            ExprKind::List(elems) => {
                // Same inference and unification order as the nested
                // `e1 :: (e2 :: ... :: [])` this literal stands for.
                let elem_tys: Vec<Type> = elems
                    .iter()
                    .map(|e| self.infer_expr(e))
                    .collect::<Result<_, _>>()?;
                let mut list_ty = Type::list(self.fresh());
                for elem_ty in elem_tys.into_iter().rev() {
                    let cons_ty = Type::list(elem_ty);
                    self.unify(&list_ty, &cons_ty, expr.span)?;
                    list_ty = cons_ty;
                }
                Ok(list_ty)
            }
            ExprKind::Cons(hd, tl) => {
                let hd_ty = self.infer_expr(hd)?;
                let tl_ty = self.infer_expr(tl)?;
                let list_ty = Type::list(hd_ty);
                self.unify(&tl_ty, &list_ty, expr.span)?;
                Ok(list_ty)
            }

            ExprKind::BinOp(op, lhs, rhs) => self.infer_binop(*op, lhs, rhs, expr.span),

            ExprKind::UnaryNeg(e) => {
                let ty = self.infer_expr(e)?;
                self.overload(ty, Overload::Neg(e.span), expr.span)
            }
            ExprKind::Not(_) => {
                unreachable!("desugared to if-then-else")
            }
            ExprKind::Template { .. } => unreachable!("desugared to its lowered form"),

            ExprKind::App(func, arg) => {
                let func_ty = self.infer_expr(func)?;
                let mut arg_ty = self.infer_expr(arg)?;
                if let Type::Arrow(param, _, _) = self.type_head(&func_ty, func.span)? {
                    self.fit_expr(arg, &mut arg_ty, param)?;
                }
                let result = self.fresh();
                let expected = self.arrow(arg_ty, result.clone());
                self.unify(&func_ty, &expected, expr.span)?;
                Ok(result)
            }

            ExprKind::Fn(pat, body) => {
                self.push_scope();
                let (param_ty, bindings) = self.infer_pat(pat)?;
                for (name, ty) in bindings {
                    self.bind(name, Scheme::mono(ty));
                }
                let body_ty = self.infer_expr(body)?;
                self.pop_scope();
                // Check exhaustiveness for the fn pattern
                let resolved = self.apply(&param_ty);
                self.check_exhaustiveness(&[pat], &resolved, expr.span)?;
                Ok(self.arrow(param_ty, body_ty))
            }

            ExprKind::If(cond, then_br, else_br) => {
                let cond_ty = self.infer_expr(cond)?;
                self.unify(&cond_ty, &Type::bool(), cond.span)?;
                let then_ty = self.infer_expr(then_br)?;
                let else_ty = self.infer_expr(else_br)?;
                self.unify(&then_ty, &else_ty, expr.span)?;
                Ok(then_ty)
            }

            ExprKind::Let(decls, body) => {
                self.push_scope();
                for d in decls {
                    self.infer_decl(d)?;
                }
                let ty = self.infer_expr(body)?;
                self.pop_scope();
                Ok(ty)
            }

            ExprKind::Case(scrutinee, branches) => {
                let scrut_ty = self.infer_expr(scrutinee)?;
                let result_var = self.fresh();
                for (pat, body) in branches {
                    self.push_scope();
                    if let PatKind::InRange(sym, target) = &pat.kind {
                        let ty = self.range_target(&scrut_ty, target, pat, scrutinee.span)?;
                        self.bind(self.interner.resolve(*sym).to_owned(), Scheme::mono(ty));
                    } else {
                        let (pat_ty, bindings) = self.infer_pat(pat)?;
                        self.unify_record_sites(
                            &pat_ty,
                            &scrut_ty,
                            pat.span,
                            Some(RecordSite::Pat(pat)),
                            Some(RecordSite::Expr(scrutinee)),
                        )?;
                        for (name, ty) in bindings {
                            self.bind(name, Scheme::mono(ty));
                        }
                    }
                    let body_ty = self.infer_expr(body)?;
                    self.unify(&body_ty, &result_var, body.span)?;
                    self.pop_scope();
                }
                // Exhaustiveness and redundancy checking
                let resolved = self.apply(&scrut_ty);
                self.charge_at(
                    WorkContext {
                        construct: WorkConstruct::Pattern,
                        span: expr.span,
                    },
                    branches.len(),
                )?;
                let pats: Vec<&Pat> = branches.iter().map(|(p, _)| p).collect();
                self.check_exhaustiveness(&pats, &resolved, expr.span)?;
                Ok(result_var)
            }

            ExprKind::Ann(e, ty_expr) => {
                let mut inferred = self.infer_expr(e)?;
                let declared = self.resolve_type_expr(ty_expr, &mut Annotation::default())?;
                self.fit_expr(e, &mut inferred, &declared)?;
                self.unify_record_sites(
                    &inferred,
                    &declared,
                    expr.span,
                    Some(RecordSite::Expr(e)),
                    Some(RecordSite::Type(ty_expr)),
                )?;
                Ok(declared)
            }

            ExprKind::Paren(e) => self.infer_expr(e),

            ExprKind::Perform(sym, arg) => {
                let name = self.interner.resolve(*sym).to_string();
                let arg_ty = self.infer_expr(arg)?;
                if let Some((declared_arg, declared_res)) =
                    self.names.effect_sigs.get(&name).cloned()
                {
                    self.unify(&arg_ty, &declared_arg, expr.span)?;
                    Ok(declared_res)
                } else {
                    Err(self.err(&format!("undeclared effect: {name}"), expr.span))
                }
            }

            ExprKind::Handle {
                body,
                return_var,
                return_body,
                handlers,
            } => {
                let body_ty = self.infer_expr(body)?;
                self.push_scope();
                let return_var_name = self.interner.resolve(*return_var).to_string();
                self.bind(return_var_name, Scheme::mono(body_ty.clone()));
                let return_ty = self.infer_expr(return_body)?;
                self.pop_scope();
                for handler in handlers {
                    self.push_scope();
                    let effect_name = self.interner.resolve(handler.effect_name).to_string();
                    let (payload_ty, effect_result_ty) = self
                        .names
                        .effect_sigs
                        .get(&effect_name)
                        .cloned()
                        .ok_or_else(|| {
                            self.err(&format!("undeclared effect: {effect_name}"), handler.span)
                        })?;
                    let payload_var_name = self.interner.resolve(handler.payload_var).to_string();
                    self.bind(payload_var_name, Scheme::mono(payload_ty));
                    let cont_ty = self.arrow(effect_result_ty, body_ty.clone());
                    let cont_var_name = self.interner.resolve(handler.cont_var).to_string();
                    self.bind(cont_var_name, Scheme::mono(cont_ty));
                    let handler_ty = self.infer_expr(&handler.body)?;
                    self.unify(&handler_ty, &return_ty, handler.body.span)?;
                    self.pop_scope();
                }
                Ok(return_ty)
            }

            ExprKind::Resume(cont, arg) => {
                let cont_ty = self.infer_expr(cont)?;
                let arg_ty = self.infer_expr(arg)?;
                let result_ty = self.fresh();
                let expected = self.arrow(arg_ty, result_ty.clone());
                self.unify(&cont_ty, &expected, expr.span)?;
                Ok(result_ty)
            }
        }
    }

    fn infer_binop(
        &mut self,
        op: BinOp,
        lhs: &Expr,
        rhs: &Expr,
        span: Span,
    ) -> Result<Type, TypeError> {
        let lhs_ty = self.infer_expr(lhs)?;
        let rhs_ty = self.infer_expr(rhs)?;

        let (expected_lhs, expected_rhs, result) = match op {
            BinOp::Pipe => unreachable!("pipeline is desugared to application"),

            // Generic arithmetic: resolve via unification
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                return self.binary_overload(lhs_ty, rhs_ty, Overload::Arithmetic, span);
            }

            // Generic comparison: resolve via unification, return bool
            BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => {
                return self.binary_overload(lhs_ty, rhs_ty, Overload::Comparison, span);
            }

            // Type-specific int ops (kept for safety)
            BinOp::AddInt | BinOp::SubInt | BinOp::MulInt | BinOp::DivInt | BinOp::ModInt => {
                (Type::int(), Type::int(), Type::int())
            }
            BinOp::LtInt | BinOp::GtInt | BinOp::LeInt | BinOp::GeInt => {
                (Type::int(), Type::int(), Type::bool())
            }

            // Type-specific word ops (kept for safety)
            BinOp::AddWord | BinOp::SubWord | BinOp::MulWord | BinOp::DivWord | BinOp::ModWord => {
                (Type::word(), Type::word(), Type::word())
            }
            BinOp::LtWord | BinOp::GtWord | BinOp::LeWord | BinOp::GeWord => {
                (Type::word(), Type::word(), Type::bool())
            }

            BinOp::ConcatStr => (Type::string(), Type::string(), Type::string()),
            BinOp::Andalso | BinOp::Orelse => {
                unreachable!("desugared to if-then-else")
            }
            BinOp::Eq | BinOp::Ne => {
                return self.binary_overload(lhs_ty, rhs_ty, Overload::Equality, span);
            }
        };

        self.unify(&lhs_ty, &expected_lhs, lhs.span)?;
        self.unify(&rhs_ty, &expected_rhs, rhs.span)?;
        Ok(result)
    }
}
