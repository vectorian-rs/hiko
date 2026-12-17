use crate::ast::*;
use crate::intern::{StringInterner, Symbol};
use crate::span::Span;
use std::collections::{HashMap, HashSet};

pub fn desugar_program(program: Program) -> Program {
    desugar_program_reserving(program, &HashSet::new())
}

/// Like [`desugar_program`], but names in `reserved` always resolve outside a
/// structure, even where a member shares the name. The compiler desugars its
/// own builtin modules this way: an alias member like `fun print text =
/// print text` must reach the raw builtin its body names, not itself.
pub fn desugar_program_reserving(mut program: Program, reserved: &HashSet<Symbol>) -> Program {
    let mut interner = std::mem::take(&mut program.interner);
    let signatures = collect_signatures(&program.decls);
    let mut decls = Vec::new();
    for decl in program.decls {
        match decl.kind {
            DeclKind::Signature(_) => {}
            DeclKind::Structure {
                name,
                signature,
                opaque,
                decls: body,
            } => {
                let module_name = interner.resolve(name).to_string();
                let signature = signature.and_then(|sig| signatures.get(&sig));
                let members = desugar_structure(
                    body,
                    &[module_name],
                    signature,
                    opaque,
                    &mut interner,
                    reserved,
                );
                // One declaration, as in Standard ML: a later member or the
                // signature may decide an earlier member's overloaded
                // operator. A `local` with no private part binds exactly
                // its body.
                decls.push(Decl {
                    kind: DeclKind::Local(Vec::new(), members),
                    span: decl.span,
                });
            }
            _ => decls.push(desugar_decl(decl, &mut interner)),
        }
    }
    program.decls = decls;
    program.interner = interner;
    program
}

fn collect_signatures(decls: &[Decl]) -> HashMap<Symbol, SignatureDecl> {
    let mut signatures = HashMap::new();
    for decl in decls {
        if let DeclKind::Signature(sig) = &decl.kind {
            signatures.insert(sig.name, sig.clone());
        }
    }
    signatures
}

fn desugar_decl(decl: Decl, interner: &mut StringInterner) -> Decl {
    let span = decl.span;
    let kind = match decl.kind {
        DeclKind::Val(pat, expr) => DeclKind::Val(desugar_pat(pat), desugar_expr(expr, interner)),
        DeclKind::ValRec(name, expr) => DeclKind::ValRec(name, desugar_expr(expr, interner)),
        DeclKind::Fun(bindings) => {
            let bindings = bindings
                .into_iter()
                .map(|b| desugar_fun_binding(b, interner))
                .collect();
            DeclKind::Fun(bindings)
        }
        DeclKind::Local(locals, body) => DeclKind::Local(
            locals
                .into_iter()
                .map(|decl| desugar_decl(decl, interner))
                .collect(),
            body.into_iter()
                .map(|decl| desugar_decl(decl, interner))
                .collect(),
        ),
        DeclKind::Signature(_) => unreachable!("signatures are removed before decl desugaring"),
        DeclKind::Structure { .. } => {
            unreachable!("structures are flattened before decl desugaring")
        }
        // No expressions or patterns inside.
        kind @ (DeclKind::Datatype(_)
        | DeclKind::TypeAlias(_)
        | DeclKind::Import(_)
        | DeclKind::ImportWithNames(_, _)
        | DeclKind::AbstractType(_)
        | DeclKind::ExportVal { .. }
        | DeclKind::Effect(_, _)) => kind,
    };
    Decl { kind, span }
}

#[derive(Clone, Default)]
struct ModuleScope {
    values: HashMap<Symbol, Symbol>,
    constructors: HashMap<Symbol, Symbol>,
    types: HashMap<Symbol, Symbol>,
    effects: HashMap<Symbol, Symbol>,
}

fn desugar_structure(
    decls: Vec<Decl>,
    module_path: &[String],
    signature: Option<&SignatureDecl>,
    opaque: bool,
    interner: &mut StringInterner,
    reserved: &HashSet<Symbol>,
) -> Vec<Decl> {
    let scope = collect_module_scope(&decls, module_path, interner, signature.is_some());
    let mut out = Vec::new();
    // `val` is not recursive: its right-hand side reads the preceding
    // binding, so member names not yet defined stay unrenamed there and
    // resolve outside the structure (`val print = print` aliases the outer
    // `print`). `fun` and `val rec` members stay mutually visible, except
    // for `reserved` names, which always resolve outside the structure.
    let mut pending: HashSet<Symbol> = scope.values.keys().copied().collect();
    let mut union = HashSet::new();
    for decl in decls {
        let skip = if matches!(decl.kind, DeclKind::Val(_, _)) {
            union.clear();
            union.extend(reserved.iter().copied());
            union.extend(pending.iter().copied());
            &union
        } else {
            reserved
        };
        let mut bound = Vec::new();
        bound_value_names(&decl, &mut bound);
        let renamed =
            rename_module_decl(decl, &scope, skip, signature.is_some(), signature.is_none());
        for name in bound {
            pending.remove(&name);
        }
        out.extend(renamed);
    }
    let mut out: Vec<Decl> = out
        .into_iter()
        .map(|decl| desugar_decl(decl, interner))
        .collect();
    if let Some(signature) = signature {
        out.extend(signature_assertions(
            signature,
            &scope,
            module_path,
            opaque,
            interner,
        ));
    }
    out
}

/// The value names a member declaration binds, without the qualified-symbol
/// interning `collect_module_scope` does.
fn bound_value_names(decl: &Decl, out: &mut Vec<Symbol>) {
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

fn collect_module_scope(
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

fn mangle_symbol(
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

/// The member's own name in a `mangle_symbol` result: `S.T.x` and `S.$x`
/// are both `x`.
pub fn member_name(mangled: &str) -> &str {
    mangled
        .rsplit_once('.')
        .map_or(mangled, |(_, own)| own)
        .trim_start_matches('$')
}

fn signature_assertions(
    signature: &SignatureDecl,
    scope: &ModuleScope,
    module_path: &[String],
    opaque: bool,
    interner: &mut StringInterner,
) -> Vec<Decl> {
    let mut out = Vec::new();
    // Walk the specs in source order (not a hash map) so the generated
    // declarations, and everything compiled from them, are deterministic.
    let mut type_specs = HashSet::new();
    for spec in &signature.specs {
        let SignatureSpec::Type { tyvars, name, span } = spec else {
            continue;
        };
        if !type_specs.insert(*name) {
            continue;
        }
        let public_sym = mangle_symbol(module_path, *name, interner, false);
        let hidden_sym = mangle_symbol(module_path, *name, interner, true);
        let kind = if opaque {
            // `:>` seals the type: only its name is visible outside.
            DeclKind::AbstractType(AbstractTypeDecl {
                tyvars: tyvars.clone(),
                name: public_sym,
                implementation: Some(hidden_sym),
                span: *span,
            })
        } else {
            // `:` is transparent: the public name is an alias of the
            // structure's own definition, so its equations stay visible.
            let ty_kind = if tyvars.is_empty() {
                TypeExprKind::Named(hidden_sym)
            } else {
                TypeExprKind::App(
                    hidden_sym,
                    tyvars
                        .iter()
                        .map(|&tv| TypeExpr {
                            kind: TypeExprKind::Var(tv),
                            span: *span,
                        })
                        .collect(),
                )
            };
            DeclKind::TypeAlias(TypeAliasDecl {
                tyvars: tyvars.clone(),
                name: public_sym,
                ty: TypeExpr {
                    kind: ty_kind,
                    span: *span,
                },
                span: *span,
            })
        };
        out.push(Decl { kind, span: *span });
    }

    for spec in &signature.specs {
        match spec {
            SignatureSpec::Type { .. } => {}
            SignatureSpec::Val { name, ty, span } => {
                let public_sym = mangle_symbol(module_path, *name, interner, false);
                let checked_sym = scope.values.get(name).copied().unwrap_or(public_sym);
                let checked_ty = remap_signature_type_expr(
                    ty.clone(),
                    module_path,
                    interner,
                    RemapMode::Hidden,
                    &type_specs,
                );
                let public_ty = remap_signature_type_expr(
                    ty.clone(),
                    module_path,
                    interner,
                    RemapMode::Public,
                    &type_specs,
                );
                let checked_expr = Expr {
                    kind: ExprKind::Ann(
                        Box::new(Expr {
                            kind: ExprKind::Var(checked_sym),
                            span: *span,
                        }),
                        checked_ty,
                    ),
                    span: *span,
                };
                out.push(Decl {
                    kind: DeclKind::Val(
                        Pat {
                            kind: PatKind::Wildcard,
                            span: *span,
                        },
                        checked_expr,
                    ),
                    span: *span,
                });
                if let Some(internal_sym) = scope.values.get(name).copied() {
                    out.push(Decl {
                        kind: DeclKind::ExportVal {
                            public_name: public_sym,
                            internal_name: internal_sym,
                            ty: public_ty,
                        },
                        span: *span,
                    });
                }
            }
        }
    }
    out
}

fn rename_module_decl(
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

fn pat_bound_names(pat: &Pat) -> HashSet<Symbol> {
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

fn unit_expr(span: Span) -> Expr {
    Expr {
        kind: ExprKind::Unit,
        span,
    }
}

#[derive(Clone, Copy)]
enum RemapMode {
    Public,
    Hidden,
}

fn remap_signature_type_expr(
    ty: TypeExpr,
    module_path: &[String],
    interner: &mut StringInterner,
    mode: RemapMode,
    type_specs: &HashSet<Symbol>,
) -> TypeExpr {
    let span = ty.span;
    let kind = match ty.kind {
        TypeExprKind::IntRange(bounds) => TypeExprKind::IntRange(bounds),
        TypeExprKind::Named(sym) => TypeExprKind::Named(remap_signature_type_name(
            sym,
            module_path,
            interner,
            mode,
            type_specs,
        )),
        TypeExprKind::Var(sym) => TypeExprKind::Var(sym),
        TypeExprKind::App(sym, args) => TypeExprKind::App(
            remap_signature_type_name(sym, module_path, interner, mode, type_specs),
            args.into_iter()
                .map(|arg| remap_signature_type_expr(arg, module_path, interner, mode, type_specs))
                .collect(),
        ),
        TypeExprKind::Arrow(lhs, rhs) => TypeExprKind::Arrow(
            Box::new(remap_signature_type_expr(
                *lhs,
                module_path,
                interner,
                mode,
                type_specs,
            )),
            Box::new(remap_signature_type_expr(
                *rhs,
                module_path,
                interner,
                mode,
                type_specs,
            )),
        ),
        TypeExprKind::Record(fields) => TypeExprKind::Record(
            fields
                .into_iter()
                .map(|f| {
                    f.map(|t| remap_signature_type_expr(t, module_path, interner, mode, type_specs))
                })
                .collect(),
        ),
        TypeExprKind::Tuple(elems) => TypeExprKind::Tuple(
            elems
                .into_iter()
                .map(|elem| {
                    remap_signature_type_expr(elem, module_path, interner, mode, type_specs)
                })
                .collect(),
        ),
        TypeExprKind::Paren(inner) => TypeExprKind::Paren(Box::new(remap_signature_type_expr(
            *inner,
            module_path,
            interner,
            mode,
            type_specs,
        ))),
    };
    TypeExpr { kind, span }
}

fn remap_signature_type_name(
    sym: Symbol,
    module_path: &[String],
    interner: &mut StringInterner,
    mode: RemapMode,
    type_specs: &HashSet<Symbol>,
) -> Symbol {
    if type_specs.contains(&sym) {
        match mode {
            RemapMode::Public => mangle_symbol(module_path, sym, interner, false),
            RemapMode::Hidden => mangle_symbol(module_path, sym, interner, true),
        }
    } else {
        sym
    }
}

fn desugar_expr(expr: Expr, interner: &mut StringInterner) -> Expr {
    let span = expr.span;
    let kind = match expr.kind {
        ExprKind::Paren(e) => return desugar_expr(*e, interner),
        ExprKind::Template { lowered, .. } => return desugar_expr(*lowered, interner),
        // List literals stay flat: as nested `Cons` cells, a long literal
        // would drive every later recursive pass one frame deeper per element.
        ExprKind::List(elems) => ExprKind::List(
            elems
                .into_iter()
                .map(|expr| desugar_expr(expr, interner))
                .collect(),
        ),
        ExprKind::BinOp(BinOp::Andalso, lhs, rhs) => ExprKind::If(
            Box::new(desugar_expr(*lhs, interner)),
            Box::new(desugar_expr(*rhs, interner)),
            Box::new(Expr {
                kind: ExprKind::BoolLit(false),
                span,
            }),
        ),
        ExprKind::BinOp(BinOp::Orelse, lhs, rhs) => ExprKind::If(
            Box::new(desugar_expr(*lhs, interner)),
            Box::new(Expr {
                kind: ExprKind::BoolLit(true),
                span,
            }),
            Box::new(desugar_expr(*rhs, interner)),
        ),
        ExprKind::BinOp(BinOp::Pipe, lhs, rhs) => ExprKind::App(
            Box::new(desugar_expr(*rhs, interner)),
            Box::new(desugar_expr(*lhs, interner)),
        ),
        ExprKind::Not(e) => ExprKind::If(
            Box::new(desugar_expr(*e, interner)),
            Box::new(Expr {
                kind: ExprKind::BoolLit(false),
                span,
            }),
            Box::new(Expr {
                kind: ExprKind::BoolLit(true),
                span,
            }),
        ),
        ExprKind::BinOp(op, lhs, rhs) => ExprKind::BinOp(
            op,
            Box::new(desugar_expr(*lhs, interner)),
            Box::new(desugar_expr(*rhs, interner)),
        ),
        ExprKind::UnaryNeg(e) => ExprKind::UnaryNeg(Box::new(desugar_expr(*e, interner))),
        ExprKind::App(f, arg) => ExprKind::App(
            Box::new(desugar_expr(*f, interner)),
            Box::new(desugar_expr(*arg, interner)),
        ),
        ExprKind::Fn(pat, body) => {
            ExprKind::Fn(desugar_pat(pat), Box::new(desugar_expr(*body, interner)))
        }
        ExprKind::If(c, t, e) => ExprKind::If(
            Box::new(desugar_expr(*c, interner)),
            Box::new(desugar_expr(*t, interner)),
            Box::new(desugar_expr(*e, interner)),
        ),
        ExprKind::Let(decls, body) => ExprKind::Let(
            decls
                .into_iter()
                .map(|decl| desugar_decl(decl, interner))
                .collect(),
            Box::new(desugar_expr(*body, interner)),
        ),
        ExprKind::Case(scrutinee, arms) => ExprKind::Case(
            Box::new(desugar_expr(*scrutinee, interner)),
            arms.into_iter()
                .map(|(pat, body)| (desugar_pat(pat), desugar_expr(body, interner)))
                .collect(),
        ),
        ExprKind::Record(fields) => ExprKind::Record(
            fields
                .into_iter()
                .map(|f| f.map(|e| desugar_expr(e, interner)))
                .collect(),
        ),
        ExprKind::Project(e, label, label_span) => {
            ExprKind::Project(Box::new(desugar_expr(*e, interner)), label, label_span)
        }
        ExprKind::Tuple(elems) => ExprKind::Tuple(
            elems
                .into_iter()
                .map(|expr| desugar_expr(expr, interner))
                .collect(),
        ),
        ExprKind::Cons(hd, tl) => ExprKind::Cons(
            Box::new(desugar_expr(*hd, interner)),
            Box::new(desugar_expr(*tl, interner)),
        ),
        ExprKind::Ann(expr, ty) => ExprKind::Ann(Box::new(desugar_expr(*expr, interner)), ty),
        ExprKind::Perform(name, arg) => {
            ExprKind::Perform(name, Box::new(desugar_expr(*arg, interner)))
        }
        ExprKind::Handle {
            body,
            return_var,
            return_body,
            handlers,
        } => ExprKind::Handle {
            body: Box::new(desugar_expr(*body, interner)),
            return_var,
            return_body: Box::new(desugar_expr(*return_body, interner)),
            handlers: handlers
                .into_iter()
                .map(|handler| EffectHandler {
                    body: desugar_expr(handler.body, interner),
                    ..handler
                })
                .collect(),
        },
        ExprKind::Resume(cont, arg) => ExprKind::Resume(
            Box::new(desugar_expr(*cont, interner)),
            Box::new(desugar_expr(*arg, interner)),
        ),
        other => other,
    };
    Expr { kind, span }
}

fn desugar_pat(pat: Pat) -> Pat {
    let span = pat.span;
    let kind = match pat.kind {
        PatKind::Paren(pat) => return desugar_pat(*pat),
        PatKind::List(pats) if !pats.is_empty() => {
            let mut result = Pat {
                kind: PatKind::List(vec![]),
                span,
            };
            for pat in pats.into_iter().rev() {
                result = Pat {
                    kind: PatKind::Cons(Box::new(desugar_pat(pat)), Box::new(result)),
                    span,
                };
            }
            return result;
        }
        PatKind::Record(fields) => {
            PatKind::Record(fields.into_iter().map(|f| f.map(desugar_pat)).collect())
        }
        PatKind::Tuple(pats) => PatKind::Tuple(pats.into_iter().map(desugar_pat).collect()),
        PatKind::Constructor(name, payload) => {
            PatKind::Constructor(name, payload.map(|payload| Box::new(desugar_pat(*payload))))
        }
        PatKind::Cons(hd, tl) => {
            PatKind::Cons(Box::new(desugar_pat(*hd)), Box::new(desugar_pat(*tl)))
        }
        PatKind::Ann(pat, ty) => PatKind::Ann(Box::new(desugar_pat(*pat)), ty),
        PatKind::As(name, pat) => PatKind::As(name, Box::new(desugar_pat(*pat))),
        other => other,
    };
    Pat { kind, span }
}

fn desugar_fun_binding(mut binding: FunBinding, interner: &mut StringInterner) -> FunBinding {
    for clause in &mut binding.clauses {
        clause.pats = clause.pats.drain(..).map(desugar_pat).collect();
        clause.body = desugar_expr(
            std::mem::replace(&mut clause.body, unit_expr(clause.span)),
            interner,
        );
    }

    if binding.clauses.len() == 1 {
        return binding;
    }

    let span = binding.span;
    let arity = binding.clauses[0].pats.len();
    // `$` cannot appear in a source identifier, so these parameters can
    // never capture a user variable referenced from a clause body.
    let arg_names: Vec<_> = (0..arity)
        .map(|i| interner.intern(&format!("$arg{i}")))
        .collect();

    let arms: Vec<(Pat, Expr)> = binding
        .clauses
        .drain(..)
        .map(|clause| {
            let pat = if arity == 1 {
                clause.pats.into_iter().next().unwrap()
            } else {
                Pat {
                    kind: PatKind::Tuple(clause.pats),
                    span: clause.span,
                }
            };
            (pat, clause.body)
        })
        .collect();

    let scrutinee = if arity == 1 {
        Expr {
            kind: ExprKind::Var(arg_names[0]),
            span,
        }
    } else {
        Expr {
            kind: ExprKind::Tuple(
                arg_names
                    .iter()
                    .map(|name| Expr {
                        kind: ExprKind::Var(*name),
                        span,
                    })
                    .collect(),
            ),
            span,
        }
    };

    let case_expr = Expr {
        kind: ExprKind::Case(Box::new(scrutinee), arms),
        span,
    };

    let pats = arg_names
        .into_iter()
        .map(|name| Pat {
            kind: PatKind::Var(name),
            span,
        })
        .collect();

    binding.clauses = vec![FunClause {
        pats,
        body: case_expr,
        span,
    }];

    binding
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    /// Desugar `src`, with each structure's members back at top level (a
    /// structure becomes a `local` with no private part).
    fn desugar(src: &str) -> Program {
        let tokens = Lexer::new(src, 0).tokenize().unwrap();
        let mut program = desugar_program(Parser::new(tokens).parse_program().unwrap());
        program.decls = std::mem::take(&mut program.decls)
            .into_iter()
            .flat_map(|decl| match decl.kind {
                DeclKind::Local(locals, body) if locals.is_empty() => body,
                kind => vec![Decl { kind, ..decl }],
            })
            .collect();
        program
    }

    #[test]
    fn a_structure_is_one_declaration() {
        let tokens = Lexer::new("structure S = struct val x = 1 val y = 2 end", 0)
            .tokenize()
            .unwrap();
        let program = desugar_program(Parser::new(tokens).parse_program().unwrap());
        assert_eq!(program.decls.len(), 1);
        assert!(
            matches!(&program.decls[0].kind, DeclKind::Local(l, b) if l.is_empty() && b.len() == 2)
        );
    }

    fn val_expr<'a>(program: &'a Program, name: &str) -> &'a Expr {
        program
            .decls
            .iter()
            .find_map(|decl| match &decl.kind {
                DeclKind::Val(pat, expr) => match pat.kind {
                    PatKind::Var(sym) if program.interner.resolve(sym) == name => Some(expr),
                    _ => None,
                },
                _ => None,
            })
            .unwrap_or_else(|| panic!("no val {name}"))
    }

    fn var_name(program: &Program, expr: &Expr) -> String {
        match &expr.kind {
            ExprKind::Var(sym) => program.interner.resolve(*sym).to_string(),
            other => panic!("expected var, got {other:?}"),
        }
    }

    #[test]
    fn range_case_qualifies_the_type_but_only_shadows_the_success_binder() {
        let program = desugar(
            "structure S = struct type T = Int range 0..1 val x = 7 val y = case x of x in T => x | _ => x end",
        );
        let ExprKind::Case(input, arms) = &val_expr(&program, "S.y").kind else {
            panic!()
        };
        let PatKind::InRange(_, target) = &arms[0].0.kind else {
            panic!()
        };
        assert!(
            matches!(target.kind, TypeExprKind::Named(n) if program.interner.resolve(n) == "S.T")
        );
        assert_eq!(var_name(&program, input), "S.x");
        assert_eq!(var_name(&program, &arms[0].1), "x");
        assert_eq!(var_name(&program, &arms[1].1), "S.x");
    }

    #[test]
    fn structure_renames_values_inside_parens() {
        let program = desugar("structure S = struct val x = 1 val y = (x) end");
        let y = val_expr(&program, "S.y");
        assert_eq!(var_name(&program, y), "S.x");
    }

    #[test]
    fn structure_exports_names_bound_under_constructor_patterns() {
        let program = desugar(
            "datatype T = Box of Int \
             structure S = struct val Box x = Box 1 val y = x end",
        );
        let bound = program
            .decls
            .iter()
            .find_map(|decl| match &decl.kind {
                DeclKind::Val(pat, _) => match &pat.kind {
                    PatKind::Constructor(_, Some(payload)) => Some(payload),
                    _ => None,
                },
                _ => None,
            })
            .expect("constructor pattern val");
        assert!(
            matches!(bound.kind, PatKind::Var(sym) if program.interner.resolve(sym) == "S.x"),
            "payload binder not exported: {bound:?}"
        );
        let y = val_expr(&program, "S.y");
        assert_eq!(var_name(&program, y), "S.x");
    }

    #[test]
    fn signature_abstract_types_follow_spec_order() {
        let program = desugar(
            "signature S = sig type D type A type C type B end \
             structure M :> S = struct type A = Int type B = Int type C = Int type D = Int end",
        );
        let names: Vec<_> = program
            .decls
            .iter()
            .filter_map(|decl| match &decl.kind {
                DeclKind::AbstractType(dt) => Some(program.interner.resolve(dt.name)),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["M.D", "M.A", "M.C", "M.B"]);
    }

    #[test]
    fn clausal_fun_parameters_do_not_capture_user_names() {
        let program = desugar("val _arg0 = 100 fun f 0 = _arg0 | f n = n");
        let DeclKind::Fun(bindings) = &program.decls[1].kind else {
            panic!("expected fun");
        };
        let clause = &bindings[0].clauses[0];
        let PatKind::Var(param) = clause.pats[0].kind else {
            panic!("expected synthesized parameter");
        };
        assert_ne!(program.interner.resolve(param), "_arg0");
        let ExprKind::Case(scrutinee, arms) = &clause.body.kind else {
            panic!("expected case");
        };
        assert_eq!(
            var_name(&program, scrutinee),
            program.interner.resolve(param)
        );
        assert_eq!(var_name(&program, &arms[0].1), "_arg0");
    }
}
