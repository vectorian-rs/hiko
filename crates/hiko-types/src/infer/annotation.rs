use std::collections::HashMap;

use hiko_syntax::ast::{TypeExpr, TypeExprKind};
use hiko_syntax::span::Span;

use super::{InferCtx, TypeError, WorkConstruct, WorkContext};
use crate::ty::Type;

/// What one type annotation has bound so far: its type variables by name,
/// and the row variable its unmarked arrows share.
#[derive(Default)]
pub(super) struct Annotation {
    pub(super) tyvars: HashMap<String, u32>,
    pub(super) row: Option<u32>,
}

impl Annotation {
    pub(super) fn with_tyvars(tyvars: HashMap<String, u32>) -> Self {
        Self { tyvars, row: None }
    }
}

impl InferCtx {
    /// The row variable that every unmarked arrow in one annotation shares.
    pub(super) fn annotation_row(&mut self, ann: &mut Annotation) -> u32 {
        match ann.row {
            Some(v) => v,
            None => {
                let v = self.fresh_id();
                ann.row = Some(v);
                v
            }
        }
    }

    pub(super) fn alias_definition(
        &self,
        name: &str,
        span: Span,
    ) -> Option<(Vec<u32>, Option<u32>, Type)> {
        let (params, row, body) = self.names.type_aliases.get(name)?;
        let context = WorkContext {
            construct: WorkConstruct::Alias,
            span,
        };
        self.charge_at(context, params.len()).ok()?;
        let body = self.copy_type(body, context).ok()?;
        Some((params.clone(), *row, body))
    }

    /// The type named `name` applied to `args`, expanding type aliases.
    pub(super) fn named_type(
        &mut self,
        name: &str,
        args: Vec<Type>,
        ann: &mut Annotation,
        span: Span,
    ) -> Type {
        if let Some((params, row, body)) = self.alias_definition(name, span) {
            self.instantiate_alias(&body, &params, row, &args, ann, span)
        } else {
            let canonical = self
                .names
                .type_identities
                .get(name)
                .map_or(name, String::as_str);
            if args.is_empty() {
                Type::Con(canonical.to_string())
            } else {
                Type::App(canonical.to_string(), args)
            }
        }
    }

    // ── Type expression resolution ───────────────────────────────────

    /// An alias body with its parameters replaced by `args` and its row
    /// variable by the using annotation's.
    pub(super) fn instantiate_alias(
        &mut self,
        body: &Type,
        params: &[u32],
        row: Option<u32>,
        args: &[Type],
        ann: &mut Annotation,
        span: Span,
    ) -> Type {
        let context = WorkContext {
            construct: WorkConstruct::Alias,
            span,
        };
        let previous = self.work_context.replace(Some(context));
        let result = (|| {
            let mut mapping: HashMap<u32, Type> = params
                .iter()
                .copied()
                .zip(args)
                .map(|(param, arg)| {
                    self.charge_at(context, 1)?;
                    Ok((param, self.copy_type(arg, context)?))
                })
                .collect::<Result<_, TypeError>>()?;
            if let Some(row) = row {
                self.charge_at(context, 1)?;
                mapping.insert(row, Type::Var(self.annotation_row(ann)));
            }
            if mapping.is_empty() {
                self.copy_type(body, context)
            } else {
                self.substitute_vars_checked(body, &mapping)
            }
        })();
        self.work_context.set(previous);
        result.unwrap_or_else(|_| Type::unit())
    }

    pub(super) fn resolve_type_expr_strict(
        &mut self,
        ty_expr: &TypeExpr,
        ann: &mut Annotation,
    ) -> Result<Type, TypeError> {
        self.resolve_type_expr_inner(ty_expr, ann, true)
    }

    pub(super) fn resolve_type_expr(
        &mut self,
        ty_expr: &TypeExpr,
        ann: &mut Annotation,
    ) -> Result<Type, TypeError> {
        self.resolve_type_expr_inner(ty_expr, ann, false)
    }

    fn resolve_type_expr_inner(
        &mut self,
        ty_expr: &TypeExpr,
        ann: &mut Annotation,
        strict_tyvars: bool,
    ) -> Result<Type, TypeError> {
        match &ty_expr.kind {
            TypeExprKind::IntRange(_) => {
                Err(self.err("integer range requires a type alias", ty_expr.span))
            }
            TypeExprKind::Named(sym) => {
                let name = self.interner.resolve(*sym);
                if let Some(primitive) = Type::source_primitive(name) {
                    return Ok(primitive);
                }
                // Check type aliases (0-arg)
                if let Some((params, row, body)) = self.alias_definition(name, ty_expr.span) {
                    if params.is_empty() {
                        return Ok(self.instantiate_alias(&body, &[], row, &[], ann, ty_expr.span));
                    }
                    return Err(self.err(
                        &format!("type {name} expects {} argument(s)", params.len()),
                        ty_expr.span,
                    ));
                }
                // Check type constructors (0-arg)
                if let Some(&arity) = self.names.type_arities.get(name) {
                    if arity == 0 {
                        return Ok(Type::Con(
                            self.names
                                .type_identities
                                .get(name)
                                .map_or(name, String::as_str)
                                .to_string(),
                        ));
                    }
                    if name == "Pid" {
                        return Err(self.err(
                            "Pid needs its child's result type, as in Pid(Int); use Pid(a) in a polymorphic wrapper",
                            ty_expr.span,
                        ));
                    }
                    return Err(self.err(
                        &format!("type {name} expects {arity} argument(s)"),
                        ty_expr.span,
                    ));
                }
                Err(self.err(&format!("unknown type: {name}"), ty_expr.span))
            }
            TypeExprKind::Var(sym) => {
                let name = self.interner.resolve(*sym);
                if let Some(&v) = ann.tyvars.get(name) {
                    Ok(Type::Var(v))
                } else if strict_tyvars {
                    Err(self.err(&format!("unbound type variable: {name}"), ty_expr.span))
                } else {
                    let name = name.to_string();
                    let v = self.fresh_id();
                    ann.tyvars.insert(name, v);
                    Ok(Type::Var(v))
                }
            }
            TypeExprKind::App(sym, args) => {
                let name = self.interner.resolve(*sym).to_string();
                if Type::is_source_primitive(&name) {
                    return Err(self.err(
                        &format!("type {name} expects 0 argument(s), got {}", args.len()),
                        ty_expr.span,
                    ));
                }
                let resolved_args: Vec<Type> = args
                    .iter()
                    .map(|a| self.resolve_type_expr_inner(a, ann, strict_tyvars))
                    .collect::<Result<_, _>>()?;
                // Check alias
                if let Some((param_vars, row, body)) = self.alias_definition(&name, ty_expr.span) {
                    if param_vars.len() != resolved_args.len() {
                        return Err(self.err(
                            &format!(
                                "type {name} expects {} argument(s), got {}",
                                param_vars.len(),
                                resolved_args.len()
                            ),
                            ty_expr.span,
                        ));
                    }
                    return Ok(self.instantiate_alias(
                        &body,
                        &param_vars,
                        row,
                        &resolved_args,
                        ann,
                        ty_expr.span,
                    ));
                }
                // Check type constructor
                if let Some(&arity) = self.names.type_arities.get(&name) {
                    if arity != resolved_args.len() {
                        return Err(self.err(
                            &format!(
                                "type {name} expects {arity} argument(s), got {}",
                                resolved_args.len()
                            ),
                            ty_expr.span,
                        ));
                    }
                    let canonical = self
                        .names
                        .type_identities
                        .get(&name)
                        .cloned()
                        .unwrap_or(name);
                    return Ok(Type::App(canonical, resolved_args));
                }
                Err(self.err(&format!("unknown type constructor: {name}"), ty_expr.span))
            }
            TypeExprKind::Arrow(a, b) => {
                let a = self.resolve_type_expr_inner(a, ann, strict_tyvars)?;
                let b = self.resolve_type_expr_inner(b, ann, strict_tyvars)?;
                let row = self.annotation_row(ann);
                Ok(Type::arrow(a, b, Type::open_row(row)))
            }
            TypeExprKind::Record(fields) => {
                self.infer_record(fields, ty_expr.span, |this, field| {
                    this.resolve_type_expr_inner(field, ann, strict_tyvars)
                })
            }
            TypeExprKind::Tuple(ts) => {
                let resolved: Vec<Type> = ts
                    .iter()
                    .map(|t| self.resolve_type_expr_inner(t, ann, strict_tyvars))
                    .collect::<Result<_, _>>()?;
                Ok(Type::Tuple(resolved))
            }
            TypeExprKind::Paren(t) => self.resolve_type_expr_inner(t, ann, strict_tyvars),
        }
    }
}
