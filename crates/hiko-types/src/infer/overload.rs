use hiko_syntax::span::Span;

use super::{InferCtx, TOP_LEVEL, TypeError};
use crate::ty::Type;

/// An overloaded operator checked while its operand type was still a
/// variable. Later code in the same top-level declaration may decide the
/// type; if nothing has by its end, that is an error.
pub(super) struct PendingOverload {
    /// The operand type.
    pub(super) ty: Type,
    op: Overload,
    /// The operator expression: where the resolved type is recorded, and
    /// where an error is reported (for `~`, at its operand).
    span: Span,
}

#[derive(Clone, Copy)]
pub(super) enum Overload {
    /// Arithmetic or comparison ("arithmetic" or "comparison").
    Numeric(&'static str),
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
            Overload::Numeric(_) => &["Int", "Float", "Word"],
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
            Overload::Numeric(kind) => kind,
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
    /// Check an overloaded operator on an operand of type `ty`. A concrete
    /// type is checked now; a type still unknown waits in `pending` for
    /// later code to decide it.
    pub(super) fn overload(&mut self, ty: Type, op: Overload, span: Span) -> Result<(), TypeError> {
        let pending = PendingOverload { ty, op, span };
        if !self.check_overload(&pending, false)? {
            // Not generalized before the end of the top-level declaration,
            // so one later use decides it for every use.
            let ty = self.apply(&pending.ty);
            self.lower_levels(&ty, TOP_LEVEL);
            self.pending.push(pending);
        }
        Ok(())
    }

    /// At the end of a top-level declaration: every pending operator must
    /// have been decided by now.
    pub(super) fn finish_overloads(&mut self) -> Result<(), TypeError> {
        for pending in std::mem::take(&mut self.pending) {
            self.check_overload(&pending, true)?;
        }
        Ok(())
    }

    /// Check one overloaded operator. Returns false when its operand type
    /// is still unknown, unless `last`: at the end of the declaration an
    /// unknown operand type is an error. Hiko never picks a default.
    fn check_overload(&mut self, p: &PendingOverload, last: bool) -> Result<bool, TypeError> {
        let resolved = self.apply(&p.ty);
        if let Overload::Equality = p.op {
            if resolved.is_equality() {
                return Ok(true);
            }
            if !resolved.may_be_equality() {
                return Err(self.err(
                    &format!(
                        "= and <> require equality types, found {}",
                        self.display(&resolved)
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
        let message = match &resolved {
            Type::Var(_) if !last => return Ok(false),
            Type::Var(_) => format!(
                "cannot tell whether this {} operator is on {}: nothing in this \
                 declaration decides its operand type; add a type annotation, such as \
                 (x : Int)",
                p.op.name(),
                p.op.allowed_text()
            ),
            Type::Con(n) if p.op.allowed().contains(&n.as_str()) => {
                self.codegen.expr_types.insert(p.span, resolved);
                return Ok(true);
            }
            Type::Con(_) if resolved == Type::word() => {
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
