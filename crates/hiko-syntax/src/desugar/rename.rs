use super::scope::{ModuleScope, pat_bound_names};
use super::unit_expr;
use crate::ast::*;
use crate::intern::Symbol;
use std::collections::HashSet;

pub(super) fn rename_module_decl(
    decl: Decl,
    scope: &ModuleScope,
    local_values: &HashSet<Symbol>,
    module_hidden: bool,
    export_names: bool,
) -> Vec<Decl> {
    match decl.kind {
        DeclKind::Structure { .. } => unreachable!("nested structures are not supported yet"),
        DeclKind::Val(pat, expr) => vec![Decl {
            kind: DeclKind::Val(
                rename_pat(pat, scope, export_names || module_hidden),
                rename_expr(expr, scope, local_values),
            ),
            span: decl.span,
        }],
        DeclKind::ValRec(sym, expr) => {
            let mut env = local_values.clone();
            if !export_names && !module_hidden {
                env.insert(sym);
            }
            vec![Decl {
                kind: DeclKind::ValRec(
                    if export_names || module_hidden {
                        *scope.values.get(&sym).unwrap_or(&sym)
                    } else {
                        sym
                    },
                    rename_expr(expr, scope, &env),
                ),
                span: decl.span,
            }]
        }
        DeclKind::Fun(bindings) => {
            let recursive_values = if export_names || module_hidden {
                HashSet::new()
            } else {
                bindings.iter().map(|binding| binding.name).collect()
            };
            let bindings = bindings
                .into_iter()
                .map(|binding| {
                    rename_fun_binding(
                        binding,
                        scope,
                        local_values,
                        &recursive_values,
                        export_names || module_hidden,
                    )
                })
                .collect();
            vec![Decl {
                kind: DeclKind::Fun(bindings),
                span: decl.span,
            }]
        }
        DeclKind::Datatype(mut dt) => {
            if export_names || module_hidden {
                dt.name = *scope.types.get(&dt.name).unwrap_or(&dt.name);
                for con in &mut dt.constructors {
                    con.name = *scope.constructors.get(&con.name).unwrap_or(&con.name);
                    if let Some(payload) = con.payload.take() {
                        con.payload = Some(rename_type_expr(payload, scope));
                    }
                }
            } else {
                for con in &mut dt.constructors {
                    if let Some(payload) = con.payload.take() {
                        con.payload = Some(rename_type_expr(payload, scope));
                    }
                }
            }
            vec![Decl {
                kind: DeclKind::Datatype(dt),
                span: decl.span,
            }]
        }
        DeclKind::TypeAlias(mut ta) => {
            if export_names || module_hidden {
                ta.name = *scope.types.get(&ta.name).unwrap_or(&ta.name);
            }
            ta.ty = rename_type_expr(ta.ty, scope);
            vec![Decl {
                kind: DeclKind::TypeAlias(ta),
                span: decl.span,
            }]
        }
        DeclKind::Local(locals, body) => {
            let locals = rename_local_decl_seq(locals, scope, local_values);
            let body = if export_names {
                rename_export_decl_seq(body, scope, local_values, false, true)
            } else if module_hidden {
                rename_export_decl_seq(body, scope, local_values, true, false)
            } else {
                rename_local_decl_seq(body, scope, local_values)
            };
            vec![Decl {
                kind: DeclKind::Local(locals, body),
                span: decl.span,
            }]
        }
        kind @ (DeclKind::Import(_)
        | DeclKind::ImportWithNames(_, _)
        | DeclKind::AbstractType(_)
        | DeclKind::ExportVal { .. }) => vec![Decl {
            kind,
            span: decl.span,
        }],
        DeclKind::Signature(_) => vec![],
        DeclKind::Effect(sym, ty) => vec![Decl {
            kind: DeclKind::Effect(
                if export_names || module_hidden {
                    *scope.effects.get(&sym).unwrap_or(&sym)
                } else {
                    sym
                },
                ty.map(|ty| rename_type_expr(ty, scope)),
            ),
            span: decl.span,
        }],
    }
}

fn rename_export_decl_seq(
    decls: Vec<Decl>,
    scope: &ModuleScope,
    local_values: &HashSet<Symbol>,
    module_hidden: bool,
    export_names: bool,
) -> Vec<Decl> {
    let mut out = Vec::new();
    for decl in decls {
        out.extend(rename_module_decl(
            decl,
            scope,
            local_values,
            module_hidden,
            export_names,
        ));
    }
    out
}

fn rename_local_decl_seq(
    decls: Vec<Decl>,
    scope: &ModuleScope,
    local_values: &HashSet<Symbol>,
) -> Vec<Decl> {
    let mut out = Vec::new();
    let mut env = local_values.clone();
    for decl in decls {
        let bound = local_decl_value_names(&decl);
        out.extend(rename_module_decl(decl, scope, &env, false, false));
        env.extend(bound);
    }
    out
}

fn rename_fun_binding(
    mut binding: FunBinding,
    scope: &ModuleScope,
    local_values: &HashSet<Symbol>,
    recursive_values: &HashSet<Symbol>,
    export_names: bool,
) -> FunBinding {
    let renamed_name = if export_names {
        *scope.values.get(&binding.name).unwrap_or(&binding.name)
    } else {
        binding.name
    };
    for clause in &mut binding.clauses {
        let mut env = local_values.clone();
        env.extend(recursive_values.iter().copied());
        for pat in &clause.pats {
            env.extend(pat_bound_names(pat));
        }
        clause.body = rename_expr(
            std::mem::replace(&mut clause.body, unit_expr(clause.span)),
            scope,
            &env,
        );
        clause.pats = clause
            .pats
            .drain(..)
            .map(|pat| rename_pat(pat, scope, false))
            .collect();
    }
    binding.name = renamed_name;
    binding
}

fn rename_expr(expr: Expr, scope: &ModuleScope, local_values: &HashSet<Symbol>) -> Expr {
    let span = expr.span;
    let kind = match expr.kind {
        ExprKind::Template { lowered, .. } => return rename_expr(*lowered, scope, local_values),
        ExprKind::Var(sym) => ExprKind::Var(rename_value_symbol(sym, scope, local_values)),
        ExprKind::Constructor(sym) => {
            ExprKind::Constructor(*scope.constructors.get(&sym).unwrap_or(&sym))
        }
        ExprKind::Record(fields) => ExprKind::Record(
            fields
                .into_iter()
                .map(|f| f.map(|e| rename_expr(e, scope, local_values)))
                .collect(),
        ),
        ExprKind::Project(e, label, label_span) => ExprKind::Project(
            Box::new(rename_expr(*e, scope, local_values)),
            label,
            label_span,
        ),
        ExprKind::Tuple(elems) => ExprKind::Tuple(
            elems
                .into_iter()
                .map(|expr| rename_expr(expr, scope, local_values))
                .collect(),
        ),
        ExprKind::List(elems) => ExprKind::List(
            elems
                .into_iter()
                .map(|expr| rename_expr(expr, scope, local_values))
                .collect(),
        ),
        ExprKind::Cons(hd, tl) => ExprKind::Cons(
            Box::new(rename_expr(*hd, scope, local_values)),
            Box::new(rename_expr(*tl, scope, local_values)),
        ),
        ExprKind::BinOp(op, lhs, rhs) => ExprKind::BinOp(
            op,
            Box::new(rename_expr(*lhs, scope, local_values)),
            Box::new(rename_expr(*rhs, scope, local_values)),
        ),
        ExprKind::UnaryNeg(expr) => {
            ExprKind::UnaryNeg(Box::new(rename_expr(*expr, scope, local_values)))
        }
        ExprKind::Not(expr) => ExprKind::Not(Box::new(rename_expr(*expr, scope, local_values))),
        ExprKind::App(func, arg) => ExprKind::App(
            Box::new(rename_expr(*func, scope, local_values)),
            Box::new(rename_expr(*arg, scope, local_values)),
        ),
        ExprKind::Fn(pat, body) => {
            let mut env = local_values.clone();
            env.extend(pat_bound_names(&pat));
            ExprKind::Fn(
                rename_pat(pat, scope, false),
                Box::new(rename_expr(*body, scope, &env)),
            )
        }
        ExprKind::If(cond, then_br, else_br) => ExprKind::If(
            Box::new(rename_expr(*cond, scope, local_values)),
            Box::new(rename_expr(*then_br, scope, local_values)),
            Box::new(rename_expr(*else_br, scope, local_values)),
        ),
        ExprKind::Let(decls, body) => {
            let decls = rename_local_decl_seq(decls, scope, local_values);
            let mut env = local_values.clone();
            for decl in &decls {
                env.extend(local_decl_value_names(decl));
            }
            ExprKind::Let(decls, Box::new(rename_expr(*body, scope, &env)))
        }
        ExprKind::Case(scrutinee, arms) => ExprKind::Case(
            Box::new(rename_expr(*scrutinee, scope, local_values)),
            arms.into_iter()
                .map(|(pat, body)| {
                    let mut env = local_values.clone();
                    env.extend(pat_bound_names(&pat));
                    (
                        rename_pat(pat, scope, false),
                        rename_expr(body, scope, &env),
                    )
                })
                .collect(),
        ),
        ExprKind::Ann(expr, ty) => ExprKind::Ann(
            Box::new(rename_expr(*expr, scope, local_values)),
            rename_type_expr(ty, scope),
        ),
        ExprKind::Perform(sym, arg) => ExprKind::Perform(
            *scope.effects.get(&sym).unwrap_or(&sym),
            Box::new(rename_expr(*arg, scope, local_values)),
        ),
        ExprKind::Handle {
            body,
            return_var,
            return_body,
            handlers,
        } => {
            let body = Box::new(rename_expr(*body, scope, local_values));
            let mut return_env = local_values.clone();
            return_env.insert(return_var);
            let return_body = Box::new(rename_expr(*return_body, scope, &return_env));
            let handlers = handlers
                .into_iter()
                .map(|handler| {
                    let mut env = local_values.clone();
                    env.insert(handler.payload_var);
                    env.insert(handler.cont_var);
                    EffectHandler {
                        effect_name: *scope
                            .effects
                            .get(&handler.effect_name)
                            .unwrap_or(&handler.effect_name),
                        body: rename_expr(handler.body, scope, &env),
                        ..handler
                    }
                })
                .collect();
            ExprKind::Handle {
                body,
                return_var,
                return_body,
                handlers,
            }
        }
        ExprKind::Resume(cont, arg) => ExprKind::Resume(
            Box::new(rename_expr(*cont, scope, local_values)),
            Box::new(rename_expr(*arg, scope, local_values)),
        ),
        ExprKind::Paren(inner) => {
            ExprKind::Paren(Box::new(rename_expr(*inner, scope, local_values)))
        }
        other => other,
    };
    Expr { kind, span }
}

fn rename_pat(pat: Pat, scope: &ModuleScope, export_names: bool) -> Pat {
    let span = pat.span;
    let kind = match pat.kind {
        PatKind::InRange(sym, ty) => PatKind::InRange(sym, rename_type_expr(ty, scope)),
        PatKind::Var(sym) => PatKind::Var(if export_names {
            *scope.values.get(&sym).unwrap_or(&sym)
        } else {
            sym
        }),
        PatKind::Record(fields) => PatKind::Record(
            fields
                .into_iter()
                .map(|f| f.map(|p| rename_pat(p, scope, export_names)))
                .collect(),
        ),
        PatKind::Tuple(pats) => PatKind::Tuple(
            pats.into_iter()
                .map(|pat| rename_pat(pat, scope, export_names))
                .collect(),
        ),
        PatKind::Constructor(sym, payload) => PatKind::Constructor(
            *scope.constructors.get(&sym).unwrap_or(&sym),
            payload.map(|payload| Box::new(rename_pat(*payload, scope, export_names))),
        ),
        PatKind::Cons(hd, tl) => PatKind::Cons(
            Box::new(rename_pat(*hd, scope, export_names)),
            Box::new(rename_pat(*tl, scope, export_names)),
        ),
        PatKind::List(pats) => PatKind::List(
            pats.into_iter()
                .map(|pat| rename_pat(pat, scope, export_names))
                .collect(),
        ),
        PatKind::Ann(pat, ty) => PatKind::Ann(
            Box::new(rename_pat(*pat, scope, export_names)),
            rename_type_expr(ty, scope),
        ),
        PatKind::As(sym, pat) => PatKind::As(
            if export_names {
                *scope.values.get(&sym).unwrap_or(&sym)
            } else {
                sym
            },
            Box::new(rename_pat(*pat, scope, export_names)),
        ),
        PatKind::Paren(pat) => PatKind::Paren(Box::new(rename_pat(*pat, scope, export_names))),
        other => other,
    };
    Pat { kind, span }
}

fn rename_type_expr(ty: TypeExpr, scope: &ModuleScope) -> TypeExpr {
    let span = ty.span;
    let kind = match ty.kind {
        TypeExprKind::IntRange(bounds) => TypeExprKind::IntRange(bounds),
        TypeExprKind::Named(sym) => TypeExprKind::Named(*scope.types.get(&sym).unwrap_or(&sym)),
        TypeExprKind::Var(sym) => TypeExprKind::Var(sym),
        TypeExprKind::App(sym, args) => TypeExprKind::App(
            *scope.types.get(&sym).unwrap_or(&sym),
            args.into_iter()
                .map(|arg| rename_type_expr(arg, scope))
                .collect(),
        ),
        TypeExprKind::Arrow(lhs, rhs) => TypeExprKind::Arrow(
            Box::new(rename_type_expr(*lhs, scope)),
            Box::new(rename_type_expr(*rhs, scope)),
        ),
        TypeExprKind::Record(fields) => TypeExprKind::Record(
            fields
                .into_iter()
                .map(|f| f.map(|t| rename_type_expr(t, scope)))
                .collect(),
        ),
        TypeExprKind::Tuple(elems) => TypeExprKind::Tuple(
            elems
                .into_iter()
                .map(|arg| rename_type_expr(arg, scope))
                .collect(),
        ),
        TypeExprKind::Paren(inner) => {
            TypeExprKind::Paren(Box::new(rename_type_expr(*inner, scope)))
        }
    };
    TypeExpr { kind, span }
}

fn rename_value_symbol(sym: Symbol, scope: &ModuleScope, local_values: &HashSet<Symbol>) -> Symbol {
    if local_values.contains(&sym) {
        sym
    } else {
        *scope.values.get(&sym).unwrap_or(&sym)
    }
}

fn local_decl_value_names(decl: &Decl) -> HashSet<Symbol> {
    let mut out = HashSet::new();
    match &decl.kind {
        DeclKind::Val(pat, _) => out.extend(pat_bound_names(pat)),
        DeclKind::ValRec(sym, _) => {
            out.insert(*sym);
        }
        DeclKind::Fun(bindings) => {
            for binding in bindings {
                out.insert(binding.name);
            }
        }
        DeclKind::ExportVal { public_name, .. } => {
            out.insert(*public_name);
        }
        DeclKind::Local(_, body) => {
            for decl in body {
                out.extend(local_decl_value_names(decl));
            }
        }
        _ => {}
    }
    out
}
