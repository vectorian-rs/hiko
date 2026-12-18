use crate::ast::*;
use crate::intern::{StringInterner, Symbol};
use crate::span::Span;
use std::collections::HashSet;

mod rename;
mod scope;
mod signature;

use rename::rename_module_decl;
use scope::{bound_value_names, collect_module_scope};
use signature::{collect_signatures, signature_assertions};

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

/// The member's own name in a `mangle_symbol` result: `S.T.x` and `S.$x`
/// are both `x`.
pub fn member_name(mangled: &str) -> &str {
    mangled
        .rsplit_once('.')
        .map_or(mangled, |(_, own)| own)
        .trim_start_matches('$')
}

fn unit_expr(span: Span) -> Expr {
    Expr {
        kind: ExprKind::Unit,
        span,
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
