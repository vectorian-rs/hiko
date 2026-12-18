use std::collections::HashMap;

use hiko_syntax::ast::{Expr, ExprKind, Pat, PatKind, RecordField, TypeExpr, TypeExprKind};
use hiko_syntax::intern::StringInterner;
use hiko_syntax::span::Span;

use super::{InferCtx, TypeError, WorkConstruct, WorkContext};
use crate::ty::{Scheme, Type};

/// Syntax available at a type comparison, used only after a record mismatch.
#[derive(Clone, Copy)]
pub(super) enum RecordSite<'a> {
    Expr(&'a Expr),
    Pat(&'a Pat),
    Type(&'a TypeExpr),
}

impl<'a> RecordSite<'a> {
    fn span(self) -> Span {
        match self {
            Self::Expr(expr) => expr.span,
            Self::Pat(pat) => pat.span,
            Self::Type(ty) => ty.span,
        }
    }

    fn field(self, name: &str, interner: &StringInterner) -> Option<(Span, Self)> {
        fn find<'a, T>(
            fields: &'a [RecordField<T>],
            name: &str,
            interner: &StringInterner,
        ) -> Option<&'a RecordField<T>> {
            fields.iter().find(|f| interner.resolve(f.label) == name)
        }
        match self {
            Self::Expr(expr) => match &expr.kind {
                ExprKind::Record(fields) => {
                    let f = find(fields, name, interner)?;
                    Some((f.label_span, Self::Expr(&f.value)))
                }
                ExprKind::Paren(inner) | ExprKind::Ann(inner, _) => {
                    Self::Expr(inner).field(name, interner)
                }
                _ => None,
            },
            Self::Pat(pat) => match &pat.kind {
                PatKind::Record(fields) => {
                    let f = find(fields, name, interner)?;
                    Some((f.label_span, Self::Pat(&f.value)))
                }
                PatKind::Paren(inner) => Self::Pat(inner).field(name, interner),
                PatKind::Ann(inner, annotation) => Self::Pat(inner)
                    .field(name, interner)
                    .or_else(|| Self::Type(annotation).field(name, interner)),
                _ => None,
            },
            Self::Type(ty) => match &ty.kind {
                TypeExprKind::Record(fields) => {
                    let f = find(fields, name, interner)?;
                    Some((f.label_span, Self::Type(&f.value)))
                }
                TypeExprKind::Paren(inner) => Self::Type(inner).field(name, interner),
                _ => None,
            },
        }
    }
}

/// The path is collected from the failing field outwards, only on error.
enum RecordMismatch {
    Label(String),
    Value(String),
}

impl InferCtx {
    /// Look through links without expanding a product or a polymorphic scheme.
    pub(super) fn type_head<'a>(
        &'a self,
        mut ty: &'a Type,
        span: Span,
    ) -> Result<&'a Type, TypeError> {
        let context = WorkContext {
            construct: WorkConstruct::Inference,
            span,
        };
        while let Type::Var(id) = ty {
            self.charge_at(context, 1)?;
            let Some(next) = self.subst.get(id) else {
                break;
            };
            ty = next;
        }
        Ok(ty)
    }

    /// Bind the unbound variable `v` to `ty`, whose variables are unbound
    /// too. They now occur wherever `v` does, so none may stay above `v`'s
    /// level.
    pub(super) fn bind_var(&mut self, v: u32, ty: Type) {
        self.lower_levels(&ty, self.levels[v as usize]);
        self.subst.insert(v, ty);
    }

    /// Unify two distinct unbound variables. The newer one (higher level,
    /// then higher id) is bound to the older, so the older stays the
    /// representative: binding the other way round would let
    /// `val u0 = y  val u1 = y ...` grow `y`'s type into a chain
    /// `'a -> 'u0 -> 'u1 -> ...` that every later `apply` walks.
    fn link_vars(&mut self, a: u32, b: u32) {
        let key = |v: u32| (self.levels[v as usize], v);
        let (newer, older) = if key(a) > key(b) { (a, b) } else { (b, a) };
        if self.arithmetic_links.contains_key(&newer) {
            self.link_arithmetic(newer, older);
        }
        self.bind_var(newer, Type::Var(older));
    }

    // ── Substitution ─────────────────────────────────────────────────

    pub(super) fn apply(&self, ty: &Type) -> Type {
        self.apply_with(ty, true)
    }

    /// `apply`, charging the work counter only if `charge`: the test-only
    /// checks must not change what a program may cost.
    pub(super) fn apply_with(&self, ty: &Type, charge: bool) -> Type {
        if charge && !self.charge() {
            return Type::unit();
        }
        let apply = |t| self.apply_with(t, charge);
        match ty {
            Type::Var(v) => match self.subst.get(v) {
                Some(t) => apply(t),
                None => ty.clone(),
            },
            Type::Arrow(a, b, row) => Type::arrow(apply(a), apply(b), apply(row)),
            Type::Row(labels, tail) => match tail {
                None => ty.clone(),
                Some(tail) => extend_row(labels, apply(tail)),
            },
            Type::Tuple(ts) => Type::Tuple(ts.iter().map(apply).collect()),
            Type::Record(fields) => {
                let mut result = Vec::with_capacity(fields.len());
                for (label, ty) in fields {
                    if charge && !self.charge_amount(1 + label.len() as u64) {
                        return Type::unit();
                    }
                    result.push((label.clone(), apply(ty)));
                }
                Type::Record(result)
            }
            Type::App(n, args) => Type::App(n.clone(), args.iter().map(apply).collect()),
            // Even a shared descriptor can contribute its full spelling to a
            // diagnostic once per occurrence in an expanded product.
            Type::Range(range) if charge && !self.charge_amount(range.name().len() as u64) => {
                Type::unit()
            }
            Type::Con(_) | Type::Range(_) => ty.clone(),
        }
    }

    /// Replace type variables according to `mapping`, leaving others untouched.
    pub(super) fn substitute_vars(&self, ty: &Type, mapping: &HashMap<u32, Type>) -> Type {
        self.substitute_vars_checked(ty, mapping)
            .unwrap_or_else(|_| Type::unit())
    }

    pub(super) fn substitute_vars_checked(
        &self,
        ty: &Type,
        mapping: &HashMap<u32, Type>,
    ) -> Result<Type, TypeError> {
        let context = self.work_context.get().unwrap_or(WorkContext {
            construct: WorkConstruct::Inference,
            span: Span::dummy(),
        });
        self.charge_at(context, 1)?;
        let substitute = |ty| self.substitute_vars_checked(ty, mapping);
        Ok(match ty {
            Type::Var(v) => self.copy_type(mapping.get(v).unwrap_or(ty), context)?,
            Type::Arrow(a, b, row) => Type::arrow(substitute(a)?, substitute(b)?, substitute(row)?),
            Type::Row(labels, Some(tail)) => {
                let tail = substitute(tail)?;
                // extend_row copies labels from BOTH rows, not just the row node.
                for label in labels.iter().chain(match &tail {
                    Type::Row(more, _) => more.iter(),
                    _ => [].iter(),
                }) {
                    self.charge_at(context, 1 + label.len())?;
                }
                extend_row(labels, tail)
            }
            Type::Row(_, None) | Type::Con(_) | Type::Range(_) => self.copy_type(ty, context)?,
            Type::Tuple(ts) => Type::Tuple(ts.iter().map(substitute).collect::<Result<_, _>>()?),
            Type::Record(fields) => Self::map_record(fields, |label, ty| {
                self.charge_at(context, 1 + label.len())?;
                self.substitute_vars_checked(ty, mapping)
            })?,
            Type::App(name, args) => {
                self.charge_at(context, name.len())?;
                Type::App(
                    name.clone(),
                    args.iter().map(substitute).collect::<Result<_, _>>()?,
                )
            }
        })
    }

    pub(super) fn apply_scheme(&self, scheme: &Scheme) -> Scheme {
        Scheme {
            vars: scheme.vars.clone(),
            ty: self.apply(&scheme.ty),
        }
    }

    // ── Unification ──────────────────────────────────────────────────

    fn unify_records(
        &mut self,
        left: &[(String, Type)],
        right: &[(String, Type)],
        span: Span,
        mut mismatch: Option<&mut Vec<RecordMismatch>>,
    ) -> Result<(), TypeError> {
        let context = WorkContext {
            construct: WorkConstruct::Inference,
            span,
        };
        let mut unmatched = None;
        for (i, (name, _)) in left.iter().enumerate() {
            let Some((candidate, _)) = right.get(i) else {
                unmatched = Some(name);
                break;
            };
            self.charge_at(context, 1 + name.len().min(candidate.len()))?;
            if name != candidate {
                unmatched = Some(name.min(candidate));
                break;
            }
        }
        if let Some(name) = unmatched.or_else(|| right.get(left.len()).map(|(name, _)| name)) {
            if let Some(path) = mismatch {
                path.push(RecordMismatch::Label(name.clone()));
            }
            return Err(self.err(
                &format!("record shape mismatch: unmatched field '{name}'"),
                span,
            ));
        }
        for ((label, a), (_, b)) in left.iter().zip(right) {
            self.unify_at(a, b, span, mismatch.as_deref_mut())
                .map_err(|error| {
                    // A work-limit refusal is not about this field.
                    if self.work_exhausted() {
                        return error;
                    }
                    if let Some(path) = mismatch.as_deref_mut() {
                        path.push(RecordMismatch::Value(label.clone()));
                    }
                    self.err(
                        &format!("record field '{label}': {}", error.message),
                        error.span,
                    )
                })?;
        }
        Ok(())
    }

    pub(super) fn unify_record_sites(
        &mut self,
        left: &Type,
        right: &Type,
        span: Span,
        mut actual: Option<RecordSite<'_>>,
        mut expected: Option<RecordSite<'_>>,
    ) -> Result<(), TypeError> {
        let mut path = Vec::new();
        self.unify_at(left, right, span, Some(&mut path))
            .map_err(|mut err| {
                if path.is_empty() || self.work_exhausted() {
                    return err;
                }
                err.span = actual.or(expected).map_or(span, RecordSite::span);
                for mismatch in path.iter().rev() {
                    let (RecordMismatch::Label(name) | RecordMismatch::Value(name)) = mismatch;
                    let a = actual.and_then(|site| site.field(name, &self.interner));
                    let b = expected.and_then(|site| site.field(name, &self.interner));
                    let Some((label, value)) = a.or(b) else { break };
                    err.span = match mismatch {
                        RecordMismatch::Label(_) => label,
                        RecordMismatch::Value(_) => value.span(),
                    };
                    actual = a.map(|(_, site)| site);
                    expected = b.map(|(_, site)| site);
                }
                err
            })
    }

    pub(super) fn unify(&mut self, t1: &Type, t2: &Type, span: Span) -> Result<(), TypeError> {
        self.unify_at(t1, t2, span, None)
    }

    fn unify_at(
        &mut self,
        t1: &Type,
        t2: &Type,
        span: Span,
        mismatch: Option<&mut Vec<RecordMismatch>>,
    ) -> Result<(), TypeError> {
        let t1 = self.apply(t1);
        let t2 = self.apply(t2);
        match (&t1, &t2) {
            (Type::Var(a), Type::Var(b)) if a == b => Ok(()),
            (Type::Var(a), Type::Var(b)) => {
                self.link_vars(*a, *b);
                Ok(())
            }
            (Type::Var(v), _) => {
                if self.occurs(*v, &t2) {
                    return Err(self.err("infinite type (occurs check failed)", span));
                }
                self.bind_var(*v, t2);
                self.decide_arithmetic(*v, span)
            }
            (_, Type::Var(v)) => {
                if self.occurs(*v, &t1) {
                    return Err(self.err("infinite type (occurs check failed)", span));
                }
                self.bind_var(*v, t1);
                self.decide_arithmetic(*v, span)
            }
            (Type::Con(a), Type::Con(b)) if a == b => Ok(()),
            (Type::Range(a), Type::Range(b)) if a == b => Ok(()),
            (Type::Arrow(a1, b1, r1), Type::Arrow(a2, b2, r2)) => {
                self.unify(a1, a2, span)?;
                self.unify(b1, b2, span)?;
                self.unify(r1, r2, span)
            }
            (Type::Row(l1, t1), Type::Row(l2, t2)) => self.unify_rows(l1, t1, l2, t2, span),
            (Type::Record(left), Type::Record(right)) => {
                self.unify_records(left, right, span, mismatch)
            }
            (Type::Tuple(ts1), Type::Tuple(ts2)) if ts1.len() == ts2.len() => {
                for (a, b) in ts1.iter().zip(ts2.iter()) {
                    self.unify(a, b, span)?;
                }
                Ok(())
            }
            (Type::App(n1, args1), Type::App(n2, args2))
                if n1 == n2 && args1.len() == args2.len() =>
            {
                for (a, b) in args1.iter().zip(args2.iter()) {
                    self.unify(a, b, span).map_err(|err| {
                        if n1 == "pid" {
                            self.err(
                                &format!(
                                    "{} (matching {} with {})",
                                    err.message,
                                    self.display(&t1),
                                    self.display(&t2)
                                ),
                                err.span,
                            )
                        } else {
                            err
                        }
                    })?;
                }
                Ok(())
            }
            _ => {
                let (expected, found) =
                    Type::display_mismatch(t1, t2, &self.extension_type_names, |name| {
                        if let Some((id, _)) =
                            name.strip_prefix("$source").and_then(|n| n.split_once(':'))
                        {
                            id.parse::<u64>()
                                .ok()
                                .and_then(|id| self.source_labels.get(&id))
                                .cloned()
                                .unwrap_or_else(|| format!("source {id}"))
                        } else if let Some(abi) = hiko_builtin_meta::datatype_abi_by_key(name) {
                            abi.module.to_string()
                        } else {
                            "initial basis".to_string()
                        }
                    });
                Err(self.err(
                    &format!("type mismatch: expected {expected}, found {found}"),
                    span,
                ))
            }
        }
    }

    /// Unify the rows `{l1 | t1}` and `{l2 | t2}` (labels sorted and
    /// distinct, tails resolved). Each side's tail takes the labels only the
    /// other side has; when both are open they share a fresh tail. A closed
    /// side cannot take labels.
    fn unify_rows(
        &mut self,
        l1: &[String],
        t1: &Option<Box<Type>>,
        l2: &[String],
        t2: &Option<Box<Type>>,
        span: Span,
    ) -> Result<(), TypeError> {
        let only1: Vec<String> = l1.iter().filter(|l| !l2.contains(l)).cloned().collect();
        let only2: Vec<String> = l2.iter().filter(|l| !l1.contains(l)).cloned().collect();
        let mismatch = |this: &Self| {
            this.err(
                &format!(
                    "effect mismatch: {} and {}",
                    Type::Row(l1.to_vec(), t1.clone()),
                    Type::Row(l2.to_vec(), t2.clone())
                ),
                span,
            )
        };
        let tail_var = |tail: &Option<Box<Type>>| match tail.as_deref() {
            None => None,
            Some(Type::Var(v)) => Some(*v),
            Some(_) => unreachable!("an applied row's tail is a variable or absent"),
        };
        match (tail_var(t1), tail_var(t2)) {
            // The same tail, or both closed: the labels must agree.
            (a, b) if a == b => {
                if only1.is_empty() && only2.is_empty() {
                    Ok(())
                } else {
                    Err(mismatch(self))
                }
            }
            (Some(a), Some(b)) => {
                if only1.is_empty() && only2.is_empty() {
                    // Same labels: the tails stand for the same effects.
                    self.link_vars(a, b);
                } else {
                    let tail = self.fresh();
                    self.bind_var(a, Type::row(only2, Some(tail.clone())));
                    self.bind_var(b, Type::row(only1, Some(tail)));
                }
                Ok(())
            }
            // One side is closed: the open side may not have labels the
            // closed side lacks, and its tail takes the closed side's extra
            // labels.
            (open_tail, _) => {
                let (open, open_only, closed_only) = match open_tail {
                    Some(a) => (a, &only1, only2),
                    None => (tail_var(t2).expect("one side is open"), &only2, only1),
                };
                if !open_only.is_empty() {
                    return Err(mismatch(self));
                }
                self.bind_var(open, Type::row(closed_only, None));
                Ok(())
            }
        }
    }

    fn occurs(&self, v: u32, ty: &Type) -> bool {
        if !self.charge() {
            return false;
        }
        match ty {
            Type::Var(u) => {
                if let Some(t) = self.subst.get(u) {
                    self.occurs(v, t)
                } else {
                    v == *u
                }
            }
            Type::Arrow(a, b, row) => self.occurs(v, a) || self.occurs(v, b) || self.occurs(v, row),
            Type::Row(_, tail) => tail.as_ref().is_some_and(|tail| self.occurs(v, tail)),
            Type::Tuple(ts) | Type::App(_, ts) => ts.iter().any(|t| self.occurs(v, t)),
            Type::Record(fields) => fields.iter().any(|(_, t)| self.occurs(v, t)),
            Type::Con(_) | Type::Range(_) => false,
        }
    }
}

/// `{labels | tail}` with an applied `tail`: a row tail is merged in, so
/// the result's tail is a variable or absent. Both label lists are sorted,
/// so they merge without sorting again.
pub(super) fn extend_row(labels: &[String], tail: Type) -> Type {
    match tail {
        Type::Row(more, rest) => {
            let mut all = Vec::with_capacity(labels.len() + more.len());
            let (mut i, mut j) = (0, 0);
            while i < labels.len() || j < more.len() {
                let take_left = j == more.len() || (i < labels.len() && labels[i] <= more[j]);
                let next = if take_left {
                    i += 1;
                    &labels[i - 1]
                } else {
                    j += 1;
                    &more[j - 1]
                };
                if all.last() != Some(next) {
                    all.push(next.clone());
                }
            }
            Type::Row(all, rest)
        }
        tail => Type::Row(labels.to_vec(), Some(Box::new(tail))),
    }
}
