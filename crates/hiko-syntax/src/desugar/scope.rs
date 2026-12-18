use crate::ast::*;
use crate::intern::{StringInterner, Symbol};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Default)]
pub(super) struct ModuleScope {
    pub(super) values: HashMap<Symbol, Symbol>,
    pub(super) constructors: HashMap<Symbol, Symbol>,
    pub(super) types: HashMap<Symbol, Symbol>,
    pub(super) effects: HashMap<Symbol, Symbol>,
}

/// The value names a member declaration binds, without the qualified-symbol
/// interning `collect_module_scope` does.
pub(super) fn bound_value_names(decl: &Decl, out: &mut Vec<Symbol>) {
    match &decl.kind {
        DeclKind::Val(pat, _) => pat_value_names(pat, out),
        DeclKind::ValRec(name, _) => out.push(*name),
        DeclKind::Fun(bindings) => out.extend(bindings.iter().map(|binding| binding.name)),
        DeclKind::Local(_, body) => body.iter().for_each(|decl| bound_value_names(decl, out)),
        _ => {}
    }
}

fn pat_value_names(pat: &Pat, out: &mut Vec<Symbol>) {
    match &pat.kind {
        PatKind::Var(name) | PatKind::InRange(name, _) => out.push(*name),
        PatKind::As(name, inner) => {
            out.push(*name);
            pat_value_names(inner, out);
        }
        PatKind::Tuple(items) | PatKind::List(items) => {
            items.iter().for_each(|item| pat_value_names(item, out));
        }
        PatKind::Record(fields) => fields.iter().for_each(|f| pat_value_names(&f.value, out)),
        PatKind::Constructor(_, Some(payload)) => pat_value_names(payload, out),
        PatKind::Cons(head, tail) => {
            pat_value_names(head, out);
            pat_value_names(tail, out);
        }
        PatKind::Ann(inner, _) | PatKind::Paren(inner) => pat_value_names(inner, out),
        _ => {}
    }
}

pub(super) fn collect_module_scope(
    decls: &[Decl],
    module_path: &[String],
    interner: &mut StringInterner,
    hide_exports: bool,
) -> ModuleScope {
    let mut scope = ModuleScope::default();
    for decl in decls {
        collect_decl_exports(decl, &mut scope, module_path, interner, hide_exports);
    }
    scope
}

fn collect_decl_exports(
    decl: &Decl,
    scope: &mut ModuleScope,
    module_path: &[String],
    interner: &mut StringInterner,
    hide_exports: bool,
) {
    match &decl.kind {
        DeclKind::Val(
            Pat {
                kind: PatKind::Constructor(name, None),
                ..
            },
            Expr {
                kind: ExprKind::Constructor(_),
                ..
            },
        ) => {
            scope.constructors.insert(
                *name,
                mangle_symbol(module_path, *name, interner, hide_exports),
            );
        }
        DeclKind::Val(pat, _) => {
            for sym in pat_bound_names(pat) {
                scope
                    .values
                    .insert(sym, mangle_symbol(module_path, sym, interner, hide_exports));
            }
        }
        DeclKind::ValRec(sym, _) => {
            scope.values.insert(
                *sym,
                mangle_symbol(module_path, *sym, interner, hide_exports),
            );
        }
        DeclKind::Fun(bindings) => {
            for binding in bindings {
                scope.values.insert(
                    binding.name,
                    mangle_symbol(module_path, binding.name, interner, hide_exports),
                );
            }
        }
        DeclKind::Datatype(dt) => {
            scope.types.insert(
                dt.name,
                mangle_symbol(module_path, dt.name, interner, hide_exports),
            );
            for con in &dt.constructors {
                scope.constructors.insert(
                    con.name,
                    mangle_symbol(module_path, con.name, interner, hide_exports),
                );
            }
        }
        DeclKind::TypeAlias(ta) => {
            scope.types.insert(
                ta.name,
                mangle_symbol(module_path, ta.name, interner, hide_exports),
            );
        }
        DeclKind::Local(_, body) => {
            for decl in body {
                collect_decl_exports(decl, scope, module_path, interner, hide_exports);
            }
        }
        DeclKind::Signature(_)
        | DeclKind::Import(_)
        | DeclKind::ImportWithNames(_, _)
        | DeclKind::Structure { .. }
        | DeclKind::AbstractType(_)
        | DeclKind::ExportVal { .. } => {}
        DeclKind::Effect(sym, _) => {
            scope.effects.insert(
                *sym,
                mangle_symbol(module_path, *sym, interner, hide_exports),
            );
        }
    }
}

pub(super) fn mangle_symbol(
    module_path: &[String],
    sym: Symbol,
    interner: &mut StringInterner,
    hidden: bool,
) -> Symbol {
    let mut qualified = module_path.join(".");
    if !qualified.is_empty() {
        qualified.push('.');
    }
    if hidden {
        qualified.push('$');
    }
    qualified.push_str(interner.resolve(sym));
    interner.intern(&qualified)
}

pub(super) fn pat_bound_names(pat: &Pat) -> HashSet<Symbol> {
    let mut out = HashSet::new();
    collect_pat_bound_names(pat, &mut out);
    out
}

fn collect_pat_bound_names(pat: &Pat, out: &mut HashSet<Symbol>) {
    match &pat.kind {
        PatKind::Var(sym) | PatKind::InRange(sym, _) => {
            out.insert(*sym);
        }
        PatKind::Record(fields) => fields
            .iter()
            .for_each(|f| collect_pat_bound_names(&f.value, out)),
        PatKind::Tuple(pats) | PatKind::List(pats) => {
            for pat in pats {
                collect_pat_bound_names(pat, out);
            }
        }
        PatKind::Constructor(_, Some(payload)) => collect_pat_bound_names(payload, out),
        PatKind::Constructor(_, None) => {}
        PatKind::Cons(hd, tl) => {
            collect_pat_bound_names(hd, out);
            collect_pat_bound_names(tl, out);
        }
        PatKind::Ann(inner, _) | PatKind::Paren(inner) => collect_pat_bound_names(inner, out),
        PatKind::As(sym, inner) => {
            out.insert(*sym);
            collect_pat_bound_names(inner, out);
        }
        _ => {}
    }
}
