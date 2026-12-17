use super::scope::{ModuleScope, mangle_symbol};
use crate::ast::*;
use crate::intern::{StringInterner, Symbol};
use std::collections::{HashMap, HashSet};

pub(super) fn collect_signatures(decls: &[Decl]) -> HashMap<Symbol, SignatureDecl> {
    let mut signatures = HashMap::new();
    for decl in decls {
        if let DeclKind::Signature(sig) = &decl.kind {
            signatures.insert(sig.name, sig.clone());
        }
    }
    signatures
}

pub(super) fn signature_assertions(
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
