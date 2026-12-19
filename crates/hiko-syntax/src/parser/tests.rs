use super::*;
use crate::lexer::Lexer;

#[test]
fn record_projection_precedence() {
    let p = parse("val x = f S3.default_bucket.name\nval y = (f x).name\nval z = g a.b.c");
    let value = |i: usize| match &p.decls[i].kind {
        DeclKind::Val(_, expr) => expr,
        other => panic!("unexpected declaration {other:?}"),
    };
    let ExprKind::App(_, arg) = &value(0).kind else {
        panic!("expected application")
    };
    let ExprKind::Project(base, label, _) = &arg.kind else {
        panic!("expected projected argument")
    };
    assert_eq!(p.interner.resolve(*label), "name");
    assert!(
        matches!(base.kind, ExprKind::Var(root) if p.interner.resolve(root) == "S3.default_bucket")
    );
    assert!(
        matches!(&value(1).kind, ExprKind::Project(base, _, _) if matches!(base.kind, ExprKind::Paren(_)))
    );
    assert!(
        matches!(&value(2).kind, ExprKind::App(_, arg) if matches!(&arg.kind,
            ExprKind::Project(base, _, _) if matches!(base.kind, ExprKind::Project(..))))
    );
}

#[test]
fn let_projections_are_postfix_operands() {
    let program = parse("val b = f not let val r = {x = true} in r end.x");
    let value = |i: usize| match &program.decls[i].kind {
        DeclKind::Val(_, expr) => &expr.kind,
        other => panic!("expected value declaration: {other:?}"),
    };
    let projected_let = |expr: &Expr| matches!(&expr.kind, ExprKind::Project(receiver, ..) if matches!(receiver.kind, ExprKind::Let(..)));
    assert!(matches!(value(0), ExprKind::App(_, arg)
            if matches!(&arg.kind, ExprKind::Not(inner) if projected_let(inner))));
}

#[test]
fn retired_effect_syntax_points_at_the_keyword() {
    for (input, word) in [
        ("effect E of Int", "effect"),
        ("val x = (handle 1 with return y => y)", "handle"),
        ("val x = f (perform E 1)", "perform"),
        ("val x = let val y = resume k 1 in y end", "resume"),
        ("val x = f with", "with"),
        ("val return = 1", "return"),
    ] {
        let tokens = Lexer::new(input, 0).tokenize().unwrap();
        let error = Parser::new(tokens).parse_program().unwrap_err();
        assert_eq!(
            error.message, "local algebraic effects have been removed",
            "{input}"
        );
        assert_eq!(
            &input[error.span.start as usize..error.span.end as usize],
            word
        );
    }
}

#[test]
fn records_reject_duplicates_invalid_labels_and_excess_width() {
    for input in [
        "val x = {name = 1, name = 2}",
        "fun f {name = _, name = _} = 1",
        "type T = {name : Int, name : Int}",
    ] {
        let error = Parser::new(Lexer::new(input, 0).tokenize().unwrap())
            .parse_program()
            .unwrap_err();
        assert!(error.message.contains("duplicate record field"));
        assert_eq!(error.span.start as usize, input.rfind("name").unwrap());
    }
    for input in [
        "val x = {Name = 1}",
        "val x = {_name = 1}",
        "val x = {true = 1}",
        "val x = {name = 1,}",
        "val x = {name}",
        "val x = r.Name",
    ] {
        assert!(
            Parser::new(Lexer::new(input, 0).tokenize().unwrap())
                .parse_program()
                .is_err(),
            "{input}"
        );
    }
    for (prefix, separator, value, suffix) in [
        ("val r = ", " = ", "0", ""),
        ("fun f ", " = ", "_", " = 0"),
        ("type T = ", " : ", "Int", ""),
    ] {
        let input = |n: usize| {
            let fields = (0..n)
                .map(|i| format!("f{i}{separator}{value}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{prefix}{{{fields}}}{suffix}")
        };
        parse(&input(255));
        let bad = input(256);
        let error = Parser::new(Lexer::new(&bad, 0).tokenize().unwrap())
            .parse_program()
            .unwrap_err();
        assert_eq!(error.message, "record has more than 255 fields");
        assert_eq!(error.span.start as usize, bad.find("f255").unwrap());
    }
}

fn parse(input: &str) -> Program {
    let mut lexer = Lexer::new(input, 0);
    let tokens = lexer.tokenize().expect("lex error");
    let mut parser = Parser::new(tokens);
    parser.parse_program().expect("parse error")
}

fn parse_err(input: &str) -> String {
    let mut lexer = Lexer::new(input, 0);
    let tokens = lexer.tokenize().expect("lex error");
    let mut parser = Parser::new(tokens);
    parser.parse_program().unwrap_err().message
}

#[test]
fn test_val_binding() {
    let prog = parse("val x = 42");
    assert_eq!(prog.decls.len(), 1);
    assert!(matches!(&prog.decls[0].kind, DeclKind::Val(_, _)));
}

#[test]
fn test_val_rec() {
    let prog = parse("val rec f = fn x => x");
    if let DeclKind::ValRec(name, _) = &prog.decls[0].kind {
        assert_eq!(prog.interner.resolve(*name), "f");
    } else {
        panic!("expected ValRec");
    }
}

#[test]
fn test_val_rec_requires_fn() {
    assert_eq!(
        parse_err("val rec x = 1"),
        "val rec requires fn on the right-hand side"
    );
}

#[test]
fn test_app_with_unary_neg() {
    // f ~1 should parse as App(f, UnaryNeg(1))
    let prog = parse("val x = f ~1");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        if let ExprKind::App(_, ref arg) = expr.kind {
            assert!(matches!(&arg.kind, ExprKind::UnaryNeg(_)));
        } else {
            panic!("expected App");
        }
    }
}

#[test]
fn test_app_with_not() {
    let prog = parse("val x = f not true");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        if let ExprKind::App(_, ref arg) = expr.kind {
            assert!(matches!(&arg.kind, ExprKind::Not(_)));
        } else {
            panic!("expected App");
        }
    }
}

#[test]
fn test_constructor_with_unary_neg() {
    let prog = parse("val x = Some ~1");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        if let ExprKind::App(_, ref arg) = expr.kind {
            assert!(matches!(&arg.kind, ExprKind::UnaryNeg(_)));
        } else {
            panic!("expected App");
        }
    }
}

#[test]
fn test_fun_simple() {
    let prog = parse("fun add x y = x + y");
    if let DeclKind::Fun(bindings) = &prog.decls[0].kind {
        assert_eq!(prog.interner.resolve(bindings[0].name), "add");
        assert_eq!(bindings[0].clauses[0].pats.len(), 2);
    } else {
        panic!("expected fun");
    }
}

#[test]
fn test_fun_clausal() {
    let prog = parse("fun f 0 = 1 | f n = n");
    if let DeclKind::Fun(bindings) = &prog.decls[0].kind {
        assert_eq!(bindings[0].clauses.len(), 2);
    } else {
        panic!("expected fun");
    }
}

#[test]
fn test_fun_clauses_must_agree_on_arity() {
    assert_eq!(
        parse_err("fun f 0 = 1 | f n _ = n"),
        "clauses of 'f' take different numbers of arguments: 1 and 2"
    );
    assert_eq!(
        parse_err("fun f 0 0 = 1 | f n = n"),
        "clauses of 'f' take different numbers of arguments: 2 and 1"
    );
}

#[test]
fn test_fun_mutual() {
    let prog = parse("fun f x = g x and g y = f y");
    if let DeclKind::Fun(bindings) = &prog.decls[0].kind {
        assert_eq!(bindings.len(), 2);
        assert_eq!(prog.interner.resolve(bindings[0].name), "f");
        assert_eq!(prog.interner.resolve(bindings[1].name), "g");
    } else {
        panic!("expected fun");
    }
}

#[test]
fn test_datatype_simple() {
    let prog = parse("datatype Shape = Circle of Float | Rect of Float * Float");
    if let DeclKind::Datatype(dt) = &prog.decls[0].kind {
        assert_eq!(prog.interner.resolve(dt.name), "Shape");
        assert_eq!(dt.tyvars.len(), 0);
        assert_eq!(dt.constructors.len(), 2);
    } else {
        panic!("expected datatype");
    }
}

#[test]
fn test_datatype_parameterized() {
    let prog = parse("datatype Option(a) = None | Some of a");
    if let DeclKind::Datatype(dt) = &prog.decls[0].kind {
        let tyvars: Vec<&str> = dt
            .tyvars
            .iter()
            .map(|s| prog.interner.resolve(*s))
            .collect();
        assert_eq!(tyvars, vec!["a"]);
        assert_eq!(dt.constructors.len(), 2);
    } else {
        panic!("expected datatype");
    }
}

#[test]
fn test_datatype_multi_param() {
    let prog = parse("datatype Either(a, b) = Left of a | Right of b");
    if let DeclKind::Datatype(dt) = &prog.decls[0].kind {
        let tyvars: Vec<&str> = dt
            .tyvars
            .iter()
            .map(|s| prog.interner.resolve(*s))
            .collect();
        assert_eq!(tyvars, vec!["a", "b"]);
    } else {
        panic!("expected datatype");
    }
}

#[test]
fn range_bounds_keep_leaf_spans() {
    let source = "type Signed = Int range Int.min..~42";
    let prog = parse(source);
    let DeclKind::TypeAlias(alias) = &prog.decls[0].kind else {
        panic!()
    };
    let TypeExprKind::IntRange(bounds) = &alias.ty.kind else {
        panic!()
    };
    let [lo, hi] = **bounds;
    assert_eq!((lo.value, hi.value), (i64::MIN, -42));
    let slice = |span: Span| &source[span.start as usize..span.end as usize];
    assert_eq!(slice(lo.span), "Int.min");
    assert_eq!(slice(hi.span), "~42");
    assert_eq!(slice(alias.ty.span), "Int range Int.min..~42");
}

#[test]
fn invalid_bounds_do_not_extend_integer_lexing() {
    for source in [
        "type T = Int range ~9223372036854775808 .. 0",
        "type T = Int range 0 .. 9223372036854775808",
    ] {
        assert!(Lexer::new(source, 0).tokenize().is_err());
    }
    let source = "type T = Int range 1 .. ~2";
    let err = Parser::new(Lexer::new(source, 0).tokenize().unwrap())
        .parse_program()
        .unwrap_err();
    assert!(err.message.contains("upper bound"));
    assert_eq!(
        &source[err.span.start as usize..err.span.end as usize],
        "~2"
    );
}

#[test]
fn test_type_alias() {
    let prog = parse("type Point = Float * Float");
    assert!(matches!(&prog.decls[0].kind, DeclKind::TypeAlias(_)));
}

#[test]
fn test_use_decl_reports_removal_guidance() {
    let err = parse_err(r#"use "./foo.hml""#);
    assert_eq!(
        err,
        "use was removed; use import Proj.<Module> for local modules under src/"
    );
}

#[test]
fn test_import_decl() {
    let prog = parse("import Std.List");
    assert!(
        matches!(&prog.decls[0].kind, DeclKind::Import(name) if prog.interner.resolve(*name) == "Std.List")
    );
}

#[test]
fn test_import_decl_accepts_reserved_internal_package() {
    let prog = parse("import __Builtin.Filesystem");
    assert!(
        matches!(&prog.decls[0].kind, DeclKind::Import(name) if prog.interner.resolve(*name) == "__Builtin.Filesystem")
    );
}

#[test]
fn test_import_decl_with_exposed_names() {
    let prog = parse("import Std.Result (type Result, Ok, map)");
    match &prog.decls[0].kind {
        DeclKind::ImportWithNames(name, names) => {
            assert_eq!(prog.interner.resolve(*name), "Std.Result");
            let [
                ImportSelector::Type(ty, span),
                ImportSelector::Value(ok, _),
                ImportSelector::Value(map, _),
            ] = names[..]
            else {
                panic!("expected a type, constructor and value selector");
            };
            assert_eq!(prog.interner.resolve(ty), "Result");
            assert_eq!(prog.interner.resolve(ok), "Ok");
            assert_eq!(prog.interner.resolve(map), "map");
            assert_eq!(span, Span::new(0, 24, 30));
        }
        other => panic!("expected import-with-names, got {other:?}"),
    }
}

#[test]
fn canonical_type_syntax_rejects_malformed_forms() {
    for (src, token, message) in [
        (
            "type Box() = Int",
            ")",
            "expected a lowercase type variable",
        ),
        ("type Box(a, a) = Int", "a", "duplicate type parameter 'a'"),
        (
            "type Box(result) = Int",
            "result",
            "choose another parameter name",
        ),
        ("type Box = word", "word", "use Word instead of word"),
        ("type Box = List()", ")", "expected type"),
        ("type Box = a(Int)", "(", "expected declaration"),
        ("type Box = Int list", "list", "expected declaration"),
        ("type Box = M.box", "box", "expected an uppercase type name"),
        (
            "import Std.Option (type option)",
            "option",
            "expected an uppercase type name",
        ),
        ("import Std.Option (type Option.Option)", ".", "expected )"),
    ] {
        let tokens = Lexer::new(src, 7).tokenize().unwrap();
        let err = Parser::new(tokens).parse_program().unwrap_err();
        assert!(err.message.contains(message), "{src}: {err:?}");
        assert_eq!(err.span.file_id, 7);
        assert_eq!(
            &src[err.span.start as usize..err.span.end as usize],
            token,
            "{src}"
        );
    }
    parse("val string = 42\nval r : {int : Int} = {int = string}");
}

#[test]
fn test_import_decl_with_empty_exposure_list_rejected() {
    let err = parse_err("import Std.Result ()");
    assert!(err.contains("cannot be empty"));
}

#[test]
fn test_import_decl_accepts_nested_names() {
    let prog = parse("import Proj.Net.Client");
    assert!(
        matches!(&prog.decls[0].kind, DeclKind::Import(name) if prog.interner.resolve(*name) == "Proj.Net.Client")
    );
}

#[test]
fn test_import_after_declaration_rejected() {
    let err = parse_err("val x = 1\nimport Std.List");
    assert!(err.contains("import must come before the first declaration"));
}

#[test]
fn test_import_inside_let_rejected() {
    let err = parse_err("val x = let import Std.List in 1 end");
    assert!(err.contains("import must come before the first declaration"));
}

#[test]
fn test_import_inside_local_rejected() {
    let err = parse_err("local import Std.List in val x = 1 end");
    assert!(err.contains("import must come before the first declaration"));
}

#[test]
fn test_import_inside_structure_rejected() {
    let err = parse_err("structure S = struct import Std.List\nval x = 1 end");
    assert!(err.contains("import must come before the first declaration"));
}

#[test]
fn test_qualified_constructor_pattern() {
    let prog = parse("val x = case y of Json.JObject fields => fields | _ => []");
    let DeclKind::Val(_, expr) = &prog.decls[0].kind else {
        panic!("expected value declaration");
    };
    let ExprKind::Case(_, branches) = &expr.kind else {
        panic!("expected case expression");
    };
    let (pat, _) = &branches[0];
    match &pat.kind {
        PatKind::Constructor(sym, Some(payload)) => {
            assert_eq!(prog.interner.resolve(*sym), "Json.JObject");
            assert!(matches!(payload.kind, PatKind::Var(_)));
        }
        other => panic!("expected qualified constructor pattern, got {other:?}"),
    }
}

#[test]
fn test_qualified_constructor_expr() {
    let prog = parse("val x = Option.Some 42");
    let DeclKind::Val(_, expr) = &prog.decls[0].kind else {
        panic!("expected value declaration");
    };
    let ExprKind::App(f, arg) = &expr.kind else {
        panic!("expected constructor application");
    };
    match (&f.kind, &arg.kind) {
        (ExprKind::Constructor(sym), ExprKind::IntLit(42)) => {
            assert_eq!(prog.interner.resolve(*sym), "Option.Some");
        }
        other => panic!("expected qualified constructor expr, got {other:?}"),
    }
}

#[test]
fn test_use_decl_rejected_in_nested_position() {
    let err = parse_err(r#"val x = let use "./foo.hml" in 1 end"#);
    assert!(err.contains("use was removed"));
}

#[test]
fn test_signature_decl() {
    let prog = parse("signature LIST = sig val fold : Int -> Int end");
    if let DeclKind::Signature(sig) = &prog.decls[0].kind {
        assert_eq!(prog.interner.resolve(sig.name), "LIST");
        assert_eq!(sig.specs.len(), 1);
    } else {
        panic!("expected signature");
    }
}

#[test]
fn test_signature_decl_with_type_spec() {
    let prog = parse("signature BOX = sig type T(a) val empty : T(a) end");
    if let DeclKind::Signature(sig) = &prog.decls[0].kind {
        assert_eq!(prog.interner.resolve(sig.name), "BOX");
        assert_eq!(sig.specs.len(), 2);
        match &sig.specs[0] {
            SignatureSpec::Type { tyvars, name, .. } => {
                assert_eq!(tyvars.len(), 1);
                assert_eq!(prog.interner.resolve(*name), "T");
            }
            _ => panic!("expected type spec"),
        }
    } else {
        panic!("expected signature");
    }
}

#[test]
fn test_structure_decl() {
    let prog = parse("structure List = struct fun fold f acc xs = acc end");
    if let DeclKind::Structure {
        name,
        signature,
        opaque,
        decls,
    } = &prog.decls[0].kind
    {
        assert_eq!(prog.interner.resolve(*name), "List");
        assert!(signature.is_none());
        assert!(!opaque);
        assert_eq!(decls.len(), 1);
    } else {
        panic!("expected structure");
    }
}

#[test]
fn test_structure_decl_with_signature() {
    let prog = parse("structure List : LIST = struct fun fold f acc xs = acc end");
    if let DeclKind::Structure {
        name,
        signature,
        opaque,
        decls,
    } = &prog.decls[0].kind
    {
        assert_eq!(prog.interner.resolve(*name), "List");
        assert_eq!(
            signature.map(|sym| prog.interner.resolve(sym)),
            Some("LIST")
        );
        assert!(!opaque);
        assert_eq!(decls.len(), 1);
    } else {
        panic!("expected structure");
    }
}

#[test]
fn test_structure_decl_with_opaque_signature() {
    let prog = parse("structure List :> LIST = struct fun fold f acc xs = acc end");
    if let DeclKind::Structure {
        name,
        signature,
        opaque,
        decls,
    } = &prog.decls[0].kind
    {
        assert_eq!(prog.interner.resolve(*name), "List");
        assert_eq!(
            signature.map(|sym| prog.interner.resolve(sym)),
            Some("LIST")
        );
        assert!(*opaque);
        assert_eq!(decls.len(), 1);
    } else {
        panic!("expected structure");
    }
}

#[test]
fn test_qualified_access_expr() {
    let prog = parse("val sum = List.fold add 0 xs");
    if let DeclKind::Val(_, expr) = &prog.decls[0].kind {
        match &expr.kind {
            ExprKind::App(func, _) => match &func.kind {
                ExprKind::App(func, _) => match &func.kind {
                    ExprKind::App(func, _) => match &func.kind {
                        ExprKind::Var(sym) => {
                            assert_eq!(prog.interner.resolve(*sym), "List.fold");
                        }
                        _ => panic!("expected qualified var"),
                    },
                    _ => panic!("expected application chain"),
                },
                _ => panic!("expected application chain"),
            },
            _ => panic!("expected application"),
        }
    } else {
        panic!("expected val");
    }
}

#[test]
fn test_qualified_type_expr() {
    let prog = parse("val x = (y : Queue.T)");
    if let DeclKind::Val(_, expr) = &prog.decls[0].kind {
        match &expr.kind {
            ExprKind::Paren(inner) => match &inner.kind {
                ExprKind::Ann(_, ty) => match &ty.kind {
                    TypeExprKind::Named(sym) => {
                        assert_eq!(prog.interner.resolve(*sym), "Queue.T");
                    }
                    _ => panic!("expected qualified named type"),
                },
                _ => panic!("expected annotation inside parens"),
            },
            _ => panic!("expected annotation"),
        }
    } else {
        panic!("expected val");
    }
}

#[test]
fn test_let_expr() {
    let prog = parse("val x = let val a = 1 in a + 2 end");
    assert!(matches!(&prog.decls[0].kind, DeclKind::Val(_, _)));
}

#[test]
fn test_case_expr() {
    let prog = parse("val x = case y of 0 => 1 | n => n");
    assert!(matches!(&prog.decls[0].kind, DeclKind::Val(_, _)));
}

#[test]
fn test_fn_expr() {
    let prog = parse("val f = fn x => x + 1");
    assert!(matches!(&prog.decls[0].kind, DeclKind::Val(_, _)));
}

#[test]
fn test_if_expr() {
    let prog = parse("val x = if true then 1 else 2");
    assert!(matches!(&prog.decls[0].kind, DeclKind::Val(_, _)));
}

#[test]
fn test_tuple_expr() {
    let prog = parse("val x = (1, 2, 3)");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        assert!(matches!(&expr.kind, ExprKind::Tuple(elems) if elems.len() == 3));
    }
}

#[test]
fn test_list_expr() {
    let prog = parse("val x = [1, 2, 3]");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        assert!(matches!(&expr.kind, ExprKind::List(elems) if elems.len() == 3));
    }
}

#[test]
fn test_cons_expr() {
    let prog = parse("val x = 1 :: 2 :: []");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        assert!(matches!(&expr.kind, ExprKind::Cons(_, _)));
    }
}

#[test]
fn test_operator_precedence() {
    // 1 + 2 * 3 should be 1 + (2 * 3)
    let prog = parse("val x = 1 + 2 * 3");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        if let ExprKind::BinOp(BinOp::Add, _, ref rhs) = expr.kind {
            assert!(matches!(&rhs.kind, ExprKind::BinOp(BinOp::Mul, _, _)));
        } else {
            panic!("expected Add at top");
        }
    }
}

#[test]
fn test_application() {
    let prog = parse("val x = f a b");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        // f a b = (f a) b
        if let ExprKind::App(ref func, _) = expr.kind {
            assert!(matches!(&func.kind, ExprKind::App(_, _)));
        } else {
            panic!("expected App");
        }
    }
}

#[test]
fn test_pattern_cons() {
    let prog = parse("val (x :: xs) = [1, 2]");
    if let DeclKind::Val(ref pat, _) = prog.decls[0].kind
        && let PatKind::Paren(ref inner) = pat.kind
    {
        assert!(matches!(&inner.kind, PatKind::Cons(_, _)));
    }
}

#[test]
fn test_pattern_constructor() {
    let prog = parse("fun f (Some x) = x | f None = 0");
    if let DeclKind::Fun(ref bindings) = prog.decls[0].kind {
        assert_eq!(bindings[0].clauses.len(), 2);
    }
}

#[test]
fn test_type_annotation() {
    let prog = parse("val x = (42 : Int)");
    assert!(matches!(&prog.decls[0].kind, DeclKind::Val(_, _)));
}

#[test]
fn test_arrow_type() {
    let prog = parse("type F = Int -> Bool");
    if let DeclKind::TypeAlias(ref ta) = prog.decls[0].kind {
        assert!(matches!(&ta.ty.kind, TypeExprKind::Arrow(_, _)));
    }
}

#[test]
fn test_type_app() {
    let prog = parse("type Xs = List(Int)");
    if let DeclKind::TypeAlias(ref ta) = prog.decls[0].kind {
        if let TypeExprKind::App(sym, _) = &ta.ty.kind {
            assert_eq!(prog.interner.resolve(*sym), "List");
        } else {
            panic!("expected App");
        }
    }
}

#[test]
fn test_type_arg_list_requires_constructor() {
    assert_eq!(
        parse_err("val x : (Int, String) = (1, \"a\")"),
        "expected )"
    );
    assert_eq!(parse_err("type T = (Int, String) -> Int"), "expected )");
    let prog = parse("type T = Either(Int, String) * (Int * String)");
    let DeclKind::TypeAlias(ref ta) = prog.decls[0].kind else {
        panic!("expected type alias");
    };
    let TypeExprKind::Tuple(elems) = &ta.ty.kind else {
        panic!("expected tuple type");
    };
    assert!(matches!(&elems[0].kind, TypeExprKind::App(_, args) if args.len() == 2));
    assert!(matches!(&elems[1].kind, TypeExprKind::Paren(_)));
}

#[test]
fn test_local_decl() {
    let prog = parse("local val x = 1 in val y = x end");
    assert!(matches!(&prog.decls[0].kind, DeclKind::Local(_, _)));
}

#[test]
fn test_negative_pattern() {
    let prog = parse("fun f ~1 = true | f _ = false");
    if let DeclKind::Fun(ref bindings) = prog.decls[0].kind
        && let PatKind::IntLit(n) = &bindings[0].clauses[0].pats[0].kind
    {
        assert_eq!(*n, -1);
    }
}

#[test]
fn test_as_pattern() {
    let prog = parse("val (x as Some _) = y");
    if let DeclKind::Val(ref pat, _) = prog.decls[0].kind
        && let PatKind::Paren(ref inner) = pat.kind
    {
        if let PatKind::As(sym, _) = &inner.kind {
            assert_eq!(prog.interner.resolve(*sym), "x");
        } else {
            panic!("expected As");
        }
    }
}

#[test]
fn test_float_operators() {
    let prog = parse("val x = 1.0 + 2.0 * 3.0");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        if let ExprKind::BinOp(BinOp::Add, _, ref rhs) = expr.kind {
            assert!(matches!(&rhs.kind, ExprKind::BinOp(BinOp::Mul, _, _)));
        } else {
            panic!("expected Add at top");
        }
    }
}

#[test]
fn test_word_literal() {
    let prog = parse("val x = 0w42");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        assert!(matches!(&expr.kind, ExprKind::WordLit(42)));
    } else {
        panic!("expected val with WordLit");
    }
}

#[test]
fn test_unit_expr() {
    let prog = parse("val x = ()");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        assert!(matches!(&expr.kind, ExprKind::Unit));
    }
}

#[test]
fn test_empty_list() {
    let prog = parse("val x = []");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        assert!(matches!(&expr.kind, ExprKind::List(elems) if elems.is_empty()));
    }
}

#[test]
fn test_orelse_right_assoc() {
    // a orelse b orelse c should be a orelse (b orelse c)
    let prog = parse("val x = a orelse b orelse c");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        if let ExprKind::BinOp(BinOp::Orelse, _, ref rhs) = expr.kind {
            assert!(matches!(&rhs.kind, ExprKind::BinOp(BinOp::Orelse, _, _)));
        } else {
            panic!("expected Orelse at top");
        }
    }
}

#[test]
fn test_andalso_right_assoc() {
    let prog = parse("val x = a andalso b andalso c");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        if let ExprKind::BinOp(BinOp::Andalso, _, ref rhs) = expr.kind {
            assert!(matches!(&rhs.kind, ExprKind::BinOp(BinOp::Andalso, _, _)));
        } else {
            panic!("expected Andalso at top");
        }
    }
}

#[test]
fn test_pipe_left_assoc() {
    let prog = parse("val x = a |> b |> c");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        if let ExprKind::BinOp(BinOp::Pipe, ref lhs, _) = expr.kind {
            assert!(matches!(&lhs.kind, ExprKind::BinOp(BinOp::Pipe, _, _)));
        } else {
            panic!("expected Pipe at top");
        }
    }
}

#[test]
fn test_pipe_has_lower_precedence_than_orelse() {
    let prog = parse("val x = a orelse b |> f");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        if let ExprKind::BinOp(BinOp::Pipe, ref lhs, _) = expr.kind {
            assert!(matches!(&lhs.kind, ExprKind::BinOp(BinOp::Orelse, _, _)));
        } else {
            panic!("expected Pipe at top");
        }
    }
}

#[test]
fn test_pipe_has_lower_precedence_than_application() {
    let prog = parse("val x = a |> f b");
    if let DeclKind::Val(_, ref expr) = prog.decls[0].kind {
        if let ExprKind::BinOp(BinOp::Pipe, _, ref rhs) = expr.kind {
            assert!(matches!(&rhs.kind, ExprKind::App(_, _)));
        } else {
            panic!("expected Pipe at top");
        }
    }
}

#[test]
fn test_open_ended_forms_are_not_applied() {
    for src in [
        "val f = fn x => x : Int [2]",
        "val f = if a then b else c : Int 2",
        "val f = case a of _ => b : Int [1]",
        "val f = fn x => x : Int + 1",
        "val f = if a then b else c < d < e",
        "val f = 1 + fn x => x : Int - 2",
        "val f = g ~if a then b else c : Int 1",
    ] {
        assert_eq!(
            parse_err(src),
            "expected declaration (val, fun, datatype, type, local, import, signature, or structure)",
            "{src}"
        );
    }
    parse("val f = (fn x => x : Int) (2)");
    parse("val f = let in g end 2");
}

#[test]
fn test_import_span_ends_at_its_last_token() {
    let src = "import Std.List (map, filter)\nval x = 1";
    let prog = parse(src);
    let span = prog.decls[0].span;
    assert_eq!(
        &src[span.start as usize..span.end as usize],
        "import Std.List (map, filter)"
    );
}

#[test]
fn test_complex_program() {
    // A realistic multi-declaration program
    let src = r#"
            datatype Option(a) = None | Some of a

            fun map_option f opt =
              case opt of
                None   => None
              | Some x => Some (f x)

            val result = map_option (fn x => x + 1) (Some 42)
        "#;
    let prog = parse(src);
    assert_eq!(prog.decls.len(), 3);
}

#[test]
fn test_modules_rejected_below_top_level() {
    let msg = "signature and structure declarations are only allowed at top level";
    for src in [
        "structure S = struct structure T = struct val x = 1 end end",
        "structure S = struct signature T = sig end end",
        "local structure T = struct val x = 1 end in end",
        "local in signature T = sig end end",
        "val z = let structure T = struct val x = 1 end in 1 end",
    ] {
        assert_eq!(parse_err(src), msg, "{src}");
    }
}

/// Run `f` on a thread with the 8 MiB stack a main thread gets: reaching
/// the nesting limit in an unoptimized build needs more than the 2 MiB
/// default test-thread stack.
fn with_main_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap();
}

/// Exact AST depth, counting the top-level declaration as 1.
fn ast_depth(prog: &Program) -> u32 {
    fn decl(d: &Decl) -> u32 {
        1 + match &d.kind {
            DeclKind::Val(p, e) => pat(p).max(expr(e)),
            DeclKind::Fun(bs) => bs
                .iter()
                .flat_map(|b| &b.clauses)
                .map(|c| c.pats.iter().map(pat).max().unwrap_or(0).max(expr(&c.body)))
                .max()
                .unwrap_or(0),
            DeclKind::TypeAlias(ta) => ty(&ta.ty),
            _ => 0,
        }
    }
    fn expr(e: &Expr) -> u32 {
        1 + match &e.kind {
            ExprKind::Tuple(es) | ExprKind::List(es) => es.iter().map(expr).max().unwrap_or(0),
            ExprKind::Cons(a, b) | ExprKind::BinOp(_, a, b) | ExprKind::App(a, b) => {
                expr(a).max(expr(b))
            }
            ExprKind::UnaryNeg(a)
            | ExprKind::Not(a)
            | ExprKind::Paren(a)
            | ExprKind::Template { lowered: a, .. } => expr(a),
            ExprKind::Ann(a, t) => expr(a).max(ty(t)),
            ExprKind::Fn(p, b) => pat(p).max(expr(b)),
            _ => 0,
        }
    }
    fn pat(p: &Pat) -> u32 {
        1 + match &p.kind {
            PatKind::Tuple(ps) => ps.iter().map(pat).max().unwrap_or(0),
            PatKind::List(ps) => ps
                .iter()
                .zip(0..)
                .map(|(p, i)| pat(p) + i)
                .max()
                .unwrap_or(0),
            PatKind::Cons(a, b) => pat(a).max(pat(b)),
            PatKind::As(_, a) | PatKind::Paren(a) | PatKind::Constructor(_, Some(a)) => pat(a),
            _ => 0,
        }
    }
    fn ty(t: &TypeExpr) -> u32 {
        1 + match &t.kind {
            TypeExprKind::App(_, ts) | TypeExprKind::Tuple(ts) => {
                ts.iter().map(ty).max().unwrap_or(0)
            }
            TypeExprKind::Arrow(a, b) => ty(a).max(ty(b)),
            TypeExprKind::Paren(a) => ty(a),
            _ => 0,
        }
    }
    prog.decls.iter().map(decl).max().unwrap_or(0)
}

#[test]
fn test_ast_depth_limit_is_exact() {
    // Each source has AST depth `extra + n + c` for the given constant.
    // At the limit it must parse; one level more must not, whether the
    // depth comes from parentheses or from an operator chain.
    type Shape = (&'static str, fn(usize, usize) -> String);
    let shapes: [Shape; 9] = [
        ("left chain, deep first operand", |m, k| {
            format!(
                "val x = {}1{}{}",
                "(".repeat(k),
                ")".repeat(k),
                " + 1".repeat(m)
            )
        }),
        ("right chain, deep last operand", |m, k| {
            format!(
                "val x = {}{}[]{}",
                "1 :: ".repeat(m),
                "(".repeat(k),
                ")".repeat(k)
            )
        }),
        ("pipe", |m, k| {
            format!(
                "val x = {}1{}{}",
                "(".repeat(k),
                ")".repeat(k),
                " |> f".repeat(m)
            )
        }),
        ("application", |m, k| {
            format!(
                "val x = {}f{}{}",
                "(".repeat(k),
                ")".repeat(k),
                " 1".repeat(m)
            )
        }),
        ("orelse", |m, k| {
            format!(
                "val x = {}{}b{}",
                "b orelse ".repeat(m),
                "(".repeat(k),
                ")".repeat(k)
            )
        }),
        ("as pattern", |m, k| {
            let names: String = (0..m).map(|i| format!("x{i} as ")).collect();
            format!("val {names}{}y{} = 1", "(".repeat(k), ")".repeat(k))
        }),
        ("list pattern", |m, k| {
            format!(
                "val [{}{}y{}] = 1",
                "_, ".repeat(m),
                "(".repeat(k),
                ")".repeat(k)
            )
        }),
        ("template", |m, k| {
            format!(
                "val x = {}$\"{}\"{}",
                "(".repeat(k),
                "{a}".repeat(m),
                ")".repeat(k)
            )
        }),
        ("type application", |m, k| {
            format!(
                "type T = {}{}Int{}",
                "List(".repeat(m),
                "(".repeat(k),
                ")".repeat(m + k)
            )
        }),
    ];
    with_main_stack(move || {
        for (name, shape) in shapes {
            for m in [0, 1, 100, 250] {
                // Find the deepest `k` that parses and check its depth.
                let k = (0..300)
                    .take_while(|&k| {
                        let src = shape(m, k);
                        let tokens = Lexer::new(&src, 0).tokenize().expect("lex error");
                        Parser::new(tokens).parse_program().is_ok()
                    })
                    .last()
                    .unwrap_or_else(|| panic!("{name}, m={m}: nothing parses"));
                let depth = ast_depth(&parse(&shape(m, k)));
                assert_eq!(depth, MAX_NESTING_DEPTH, "{name}, m={m}, k={k}");
                assert_eq!(parse_err(&shape(m, k + 1)), "nesting limit exceeded");
            }
        }
    });
}

/// The lowered form of the template bound by `val s = ...`.
fn template(src: &str) -> (Expr, StringInterner) {
    let prog = parse(src);
    let DeclKind::Val(_, expr) = &prog.decls[0].kind else {
        panic!("expected val");
    };
    let ExprKind::Template { lowered, .. } = &expr.kind else {
        panic!("expected template, got {:?}", expr.kind);
    };
    ((**lowered).clone(), prog.interner)
}

/// `^` trees as nested lists of leaves, literals quoted.
fn shape(expr: &Expr, interner: &StringInterner) -> String {
    match &expr.kind {
        ExprKind::BinOp(BinOp::ConcatStr, l, r) => {
            format!("[{} {}]", shape(l, interner), shape(r, interner))
        }
        ExprKind::StringLit(s) => format!("{s:?}"),
        ExprKind::Var(x) => interner.resolve(*x).to_string(),
        ExprKind::Ann(e, ty) => {
            let TypeExprKind::Named(name) = ty.kind else {
                panic!("expected a named type");
            };
            format!("({} : {})", shape(e, interner), interner.resolve(name))
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn test_template_lowering() {
    for (src, expected) in [
        (r#"val s = $"""#, r#""""#),
        (r#"val s = $"abc""#, r#""abc""#),
        (r#"val s = $"{x}""#, "((x : String) : String)"),
        (r#"val s = $"a{x}""#, r#"["a" x]"#),
        (r#"val s = $"{x}{x}""#, "[x x]"),
        (r#"val s = $"{x}{y}{z}""#, "[x [y z]]"),
        (r#"val s = $"{{a}}{x}\n""#, r#"["{a}" [x "\n"]]"#),
        (
            r#"val s = $"{staging}/hour={hh}""#,
            r#"[staging ["/hour=" hh]]"#,
        ),
    ] {
        let (lowered, interner) = template(src);
        assert_eq!(shape(&lowered, &interner), expected, "{src}");
    }

    // The lowered root has the template's span; a lone hole's inner
    // annotation keeps the hole's, so its type errors point there.
    let (lowered, _) = template(r#"val s = $"{x}""#);
    let ExprKind::Ann(inner, _) = &lowered.kind else {
        panic!("expected an annotation");
    };
    assert_eq!((lowered.span.start, lowered.span.end), (8, 14));
    assert_eq!((inner.span.start, inner.span.end), (11, 12));
    let (lowered, _) = template(r#"val s = $"a{x}""#);
    assert_eq!((lowered.span.start, lowered.span.end), (8, 15));

    // 200 holes and 199 separators: 399 leaves, ceil(log2 399) = 9
    // levels above them, under the declaration and the template.
    let src = format!("val s = $\"{}{{a}}\"", "{a}-".repeat(199));
    assert_eq!(ast_depth(&parse(&src)), 2 + 9 + 1);
}

#[test]
fn test_deep_nesting_is_a_parse_error() {
    with_main_stack(|| {
        let n = 100_000;
        for src in [
            format!("val x = {}1", "~ ".repeat(n)),
            format!("val x = {}true", "not ".repeat(n)),
            format!("{}{}", "local ".repeat(n), "in end ".repeat(n)),
            format!("val x = {}1{}", "(".repeat(n), ")".repeat(n)),
            // Chains are parsed in a loop but nest the AST.
            format!("val x = 1{}", " + 1".repeat(n)),
            format!("val x = {}[]", "1 :: ".repeat(n)),
            format!("val x = 1{}", " |> f".repeat(n)),
            format!("val x = \"\"{}", " ^ \"\"".repeat(n)),
            format!("val x = f{}", " 1".repeat(n)),
            format!("val x = {}true", "true andalso ".repeat(n)),
            format!("val {}y = 1", "x as ".repeat(n)),
            format!("val ({}[]) = 1", "x :: ".repeat(n)),
            format!("val [{}y] = 1", "x, ".repeat(n)),
            format!("type T = Int{}", " -> Int".repeat(n)),
            format!("type T = {}Int{}", "List(".repeat(n), ")".repeat(n)),
            // Each chain is under the limit, but nesting them is not;
            // this must fail without building (and dropping) a tree
            // tens of thousands of levels deep.
            format!(
                "val x = {}1{}",
                "(".repeat(250),
                format!("{})", " + 1".repeat(250)).repeat(250)
            ),
            format!(
                "val x = {}[]{}",
                format!("{}(", "1 :: ".repeat(250)).repeat(250),
                ")".repeat(250)
            ),
        ] {
            assert_eq!(parse_err(&src), "nesting limit exceeded");
        }
        parse(&format!("val x = {}1", "~ ".repeat(100)));
        parse(&format!(
            "{}{}",
            "local ".repeat(100),
            "in end ".repeat(100)
        ));
    });
}
