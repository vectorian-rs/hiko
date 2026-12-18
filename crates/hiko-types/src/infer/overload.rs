use hiko_syntax::span::Span;

use super::{InferCtx, TOP_LEVEL, TypeError, WorkConstruct, WorkContext};
use crate::ty::Type;

/// An overloaded operator checked while its operand type was still a
/// variable. Later code in the same top-level declaration may decide the
/// type; if nothing has by its end, that is an error.
pub(super) struct PendingOverload {
    /// The operand type.
    pub(super) ty: Type,
    /// A deferred arithmetic result must not inherit an operand's subrange.
    pub(super) result: Option<Type>,
    op: Overload,
    /// The operator expression: where the resolved type is recorded, and
    /// where an error is reported (for `~`, at its operand).
    span: Span,
}

#[derive(Clone, Copy)]
pub(super) enum Overload {
    Arithmetic,
    Comparison,
    /// `~`, with its operand's span.
    Neg(Span),
    /// `=` and `<>`: an equality type.
    Equality,
}

impl Overload {
    /// The operand types a numeric operator accepts, by internal name.
    /// Equality has its own check and no such list.
    fn allowed(self) -> &'static [&'static str] {
        match self {
            Overload::Arithmetic | Overload::Comparison => &["Int", "Float", "Word"],
            Overload::Neg(_) => &["Int", "Float"],
            Overload::Equality => unreachable!("equality accepts any equality type"),
        }
    }

    /// `allowed` as text: "Int, Float or Word".
    fn allowed_text(self) -> String {
        let (last, rest) = self
            .allowed()
            .split_last()
            .expect("a numeric operator accepts a type");
        if rest.is_empty() {
            (*last).to_string()
        } else {
            format!("{} or {last}", rest.join(", "))
        }
    }

    fn name(self) -> &'static str {
        match self {
            Overload::Arithmetic => "arithmetic",
            Overload::Comparison => "comparison",
            Overload::Neg(_) => "~",
            Overload::Equality => "= and <>",
        }
    }
}

impl PendingOverload {
    fn err_span(&self) -> Span {
        match self.op {
            Overload::Neg(operand) => operand,
            _ => self.span,
        }
    }
}

impl InferCtx {
    /// Only scalar operators use the representation. In particular, equality
    /// on two products still requires exact agreement of their fields.
    fn operand_repr(&self, ty: Type, span: Span) -> Result<Type, TypeError> {
        if matches!(self.type_head(&ty, span)?, Type::Range(_)) {
            Ok(Type::int())
        } else {
            Ok(ty)
        }
    }

    pub(super) fn binary_overload(
        &mut self,
        lhs: Type,
        rhs: Type,
        op: Overload,
        span: Span,
    ) -> Result<Type, TypeError> {
        let lhs = self.operand_repr(lhs, span)?;
        let rhs = self.operand_repr(rhs, span)?;
        self.unify(&lhs, &rhs, span)?;
        self.overload(lhs, op, span)
    }

    /// Check an overloaded operator on an operand of type `ty`. A concrete
    /// type is checked now; a type still unknown waits in `pending` for
    /// later code to decide it.
    pub(super) fn overload(
        &mut self,
        ty: Type,
        op: Overload,
        span: Span,
    ) -> Result<Type, TypeError> {
        let mut pending = PendingOverload {
            ty,
            result: None,
            op,
            span,
        };
        let arithmetic = matches!(op, Overload::Arithmetic | Overload::Neg(_));
        let resolved = self.apply(&pending.ty);
        if self.check_overload(&pending, &resolved, false)? {
            return if arithmetic {
                self.operand_repr(pending.ty, span)
            } else {
                Ok(Type::bool())
            };
        }
        // Both sides must remain monomorphic until the declaration ends.
        self.lower_levels(&resolved, TOP_LEVEL);
        let result = if arithmetic {
            let Type::Var(operand) = resolved else {
                unreachable!("only variable numeric operands wait")
            };
            let id = self.fresh_id();
            self.link_arithmetic(operand, id);
            let result = Type::Var(id);
            self.lower_levels(&result, TOP_LEVEL);
            pending.result = Some(result.clone());
            result
        } else {
            Type::bool()
        };
        self.pending.push(pending);
        Ok(result)
    }

    /// Operands and results share a representation, not an exact type. Keep
    /// links on variable merges too, without rescanning all pending operators.
    pub(super) fn link_arithmetic(&mut self, a: u32, b: u32) {
        self.arithmetic_links.entry(a).or_default().push(b);
        self.arithmetic_links.entry(b).or_default().push(a);
    }

    /// Propagate at the first concrete binding, not at declaration end: a
    /// conflicting later use must still fail at that use. Drain iteratively
    /// before unifying so chains of operations don't recurse through links.
    pub(super) fn decide_arithmetic(&mut self, v: u32, span: Span) -> Result<(), TypeError> {
        let Some(mut work) = self.arithmetic_links.remove(&v) else {
            return Ok(());
        };
        let context = WorkContext {
            construct: WorkConstruct::Inference,
            span,
        };
        let mut peers = Vec::new();
        while let Some(id) = work.pop() {
            self.charge_at(context, 1)?;
            if let Some(links) = self.arithmetic_links.remove(&id) {
                work.extend(links);
                if !self.subst.contains_key(&id) {
                    peers.push(id);
                }
            }
        }
        let repr = self.operand_repr(Type::Var(v), span)?;
        for id in peers {
            self.unify(&Type::Var(id), &repr, span)?;
        }
        Ok(())
    }

    /// At the end of a top-level declaration: every pending operator must
    /// have been decided by now.
    pub(super) fn finish_overloads(&mut self) -> Result<(), TypeError> {
        for pending in std::mem::take(&mut self.pending) {
            if let Some(result) = &pending.result
                && matches!(self.type_head(result, pending.span)?, Type::Range(_))
            {
                return Err(self.err(
                    "arithmetic cannot produce a constrained integer range",
                    pending.span,
                ));
            }
            let resolved = self.apply(&pending.ty);
            self.check_overload(&pending, &resolved, true)?;
        }
        Ok(())
    }

    /// Check one overloaded operator. Returns false when its operand type
    /// is still unknown, unless `last`: at the end of the declaration an
    /// unknown operand type is an error. Hiko never picks a default.
    fn check_overload(
        &mut self,
        p: &PendingOverload,
        resolved: &Type,
        last: bool,
    ) -> Result<bool, TypeError> {
        if let Overload::Equality = p.op {
            if resolved.is_equality() {
                return Ok(true);
            }
            if !resolved.may_be_equality() {
                return Err(self.err(
                    &format!(
                        "= and <> require equality types, found {}",
                        self.display(resolved)
                    ),
                    p.err_span(),
                ));
            }
            if !last {
                return Ok(false);
            }
            return Err(self.err(
                "cannot tell what type = or <> compares here: nothing in this \
                 declaration decides the type of its operands, and equality needs a \
                 known type; add a type annotation",
                p.err_span(),
            ));
        }
        let message = match resolved {
            Type::Var(_) if !last => return Ok(false),
            Type::Var(_) => format!(
                "cannot tell whether this {} operator is on {}: nothing in this \
                 declaration decides its operand type; add a type annotation, such as \
                 (x : Int)",
                p.op.name(),
                p.op.allowed_text()
            ),
            Type::Range(_) => {
                self.codegen.expr_types.insert(p.span, Type::int());
                return Ok(true);
            }
            Type::Con(n) if p.op.allowed().contains(&n.as_str()) => {
                self.codegen.expr_types.insert(p.span, resolved.clone());
                return Ok(true);
            }
            Type::Con(_) if *resolved == Type::word() => {
                "cannot negate word value, words are unsigned".to_string()
            }
            other => {
                let (name, verb) = match p.op {
                    Overload::Neg(_) => ("~".to_string(), "requires"),
                    _ => (format!("{} operators", p.op.name()), "require"),
                };
                format!(
                    "{name} {verb} {}, found {}",
                    p.op.allowed_text(),
                    self.display(other)
                )
            }
        };
        Err(self.err(&message, p.err_span()))
    }
}
