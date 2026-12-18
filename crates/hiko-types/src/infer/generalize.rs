use std::collections::HashMap;
#[cfg(any(test, feature = "check-generalization"))]
use std::collections::HashSet;

use super::InferCtx;
use crate::ty::{Scheme, Type};

impl InferCtx {
    /// Run `f` one level deeper: inference of a let-bound right-hand side,
    /// so that `generalize` afterwards takes the variables it created and
    /// did not share with the environment. The level is restored whatever
    /// `f` returns.
    pub(super) fn at_inner_level<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.level += 1;
        let result = f(self);
        self.level -= 1;
        result
    }

    /// Lower the level of every variable of `ty` (unbound variables only) to
    /// at most `level`.
    pub(super) fn lower_levels(&mut self, ty: &Type, level: u32) {
        match ty {
            Type::Var(u) => {
                let l = &mut self.levels[*u as usize];
                *l = (*l).min(level);
            }
            Type::Arrow(a, b, row) => {
                self.lower_levels(a, level);
                self.lower_levels(b, level);
                self.lower_levels(row, level);
            }
            Type::Row(_, tail) => {
                if let Some(tail) = tail {
                    self.lower_levels(tail, level);
                }
            }
            Type::Record(fields) => fields.iter().for_each(|(_, t)| self.lower_levels(t, level)),
            Type::Tuple(ts) | Type::App(_, ts) => {
                for t in ts {
                    self.lower_levels(t, level);
                }
            }
            Type::Con(_) | Type::Range(_) => {}
        }
    }

    // ── Generalization and instantiation ─────────────────────────────

    /// Generalize `ty` over its variables above the current level: those
    /// created in the right-hand side just inferred and not shared with the
    /// environment.
    pub(super) fn generalize(&self, ty: &Type) -> Scheme {
        let ty = self.apply(ty);
        let vars: Vec<u32> = ty
            .free_vars()
            .into_iter()
            .filter(|&v| self.levels[v as usize] > self.level)
            .collect();
        #[cfg(any(test, feature = "check-generalization"))]
        self.check_levels_agree(&ty, &vars);
        Scheme { vars, ty }
    }

    /// The scheme of a binding that is not generalized (the value
    /// restriction): its type now belongs to the environment at this level.
    pub(super) fn monomorphize(&mut self, ty: &Type) -> Scheme {
        let ty = self.apply(ty);
        self.lower_levels(&ty, self.level);
        Scheme::mono(ty)
    }

    pub(super) fn instantiate(&mut self, scheme: &Scheme) -> Type {
        self.instantiate_applied(self.apply(&scheme.ty), &scheme.vars)
    }

    pub(super) fn instantiate_applied(&mut self, ty: Type, vars: &[u32]) -> Type {
        let mapping: HashMap<u32, Type> = vars.iter().map(|&v| (v, self.fresh())).collect();
        self.substitute_vars(&ty, &mapping)
    }
}

/// Checks that generalization by levels agrees with its definition, which
/// walks the environment. Slow; only in tests and with the
/// `check-generalization` feature.
#[cfg(any(test, feature = "check-generalization"))]
impl InferCtx {
    /// Levels must generalize exactly the variables of `ty` that are free
    /// nowhere in the environment.
    fn check_levels_agree(&self, ty: &Type, vars: &[u32]) {
        // Past the work limit, `apply` returns placeholders and the
        // declaration fails anyway.
        if self.work_exhausted() {
            return;
        }
        let env_vars = self.env_free_vars();
        let expected: Vec<u32> = ty
            .free_vars()
            .into_iter()
            .filter(|v| !env_vars.contains(v))
            .collect();
        assert_eq!(
            vars, expected,
            "generalization by levels disagrees for {ty}"
        );
    }

    /// The variables free in the environment, found by walking it.
    pub(super) fn env_free_vars(&self) -> HashSet<u32> {
        let mut vars = HashSet::new();
        for scope in &self.names.scopes {
            for scheme in scope.values() {
                for v in self.apply_with(&scheme.ty, false).free_vars() {
                    if !scheme.vars.contains(&v) {
                        vars.insert(v);
                    }
                }
            }
        }
        for (arg_ty, result_ty) in self.names.effect_sigs.values() {
            vars.extend(self.apply_with(arg_ty, false).free_vars());
            vars.extend(self.apply_with(result_ty, false).free_vars());
        }
        // Undecided operators' operands are not generalized: `overload`
        // lowers them to the top level. Counting them here keeps this walk
        // in step with that; generalization itself never reads `pending`.
        for pending in &self.pending {
            vars.extend(self.apply_with(&pending.ty, false).free_vars());
            if let Some(result) = &pending.result {
                vars.extend(self.apply_with(result, false).free_vars());
            }
        }
        vars
    }
}
