use hiko_syntax::{
    ast::{BinOp, DeclKind, Expr, ExprKind},
    lexer::Lexer,
    parser::Parser,
};
use tree_sitter::{InputEdit, Node, Point};

mod common;
use common::editor;

// Skip transparent precedence wrappers, but not a literal with an anonymous token.
fn compare(source: &str, expr: &Expr, mut node: Node<'_>) {
    while node.child_count() == 1 && node.named_child_count() == 1 {
        node = node.child(0).unwrap();
    }
    let range = expr.span.start as usize..expr.span.end as usize;
    assert_eq!(node.byte_range(), range, "{source}: {}", node.kind());
    let field = |name| {
        node.child_by_field_name(name)
            .unwrap_or_else(|| panic!("{source}: missing {name} in {}", node.kind()))
    };
    let check = |kind: &str| assert_eq!(node.kind(), kind, "{source}: bytes {range:?}");
    use ExprKind as E;
    match &expr.kind {
        E::App(f, x) => {
            check("application_expression");
            compare(source, f, field("function"));
            compare(source, x, field("argument"));
        }
        E::UnaryNeg(x) | E::Not(x) => {
            check(if node.parent().unwrap().kind() == "application_argument" {
                "prefixed_argument"
            } else {
                "unary_expression"
            });
            assert_eq!(
                field("operator").kind(),
                if matches!(expr.kind, E::Not(_)) {
                    "not"
                } else {
                    "~"
                },
                "{source}"
            );
            compare(source, x, field("argument"));
        }
        E::BinOp(op, left, right) => {
            check(match op {
                BinOp::Pipe => "pipe_expression",
                BinOp::Orelse => "orelse_expression",
                BinOp::Eq | BinOp::Lt => "comparison_expression",
                _ => panic!("unexpected operator {op:?}"),
            });
            compare(source, left, field("left"));
            compare(source, right, field("right"));
        }
        E::Ann(x, ty) => {
            check("annotated_expression");
            compare(source, x, field("expression"));
            assert_eq!(
                field("type").byte_range(),
                ty.span.start as usize..ty.span.end as usize
            );
        }
        E::Paren(x) => {
            check("parenthesized_expression");
            compare(source, x, node.named_child(0).unwrap());
        }
        E::Project(x, _, label) => {
            check("field_projection");
            assert_eq!(
                field("label").byte_range(),
                label.start as usize..label.end as usize
            );
            compare(source, x, field("receiver"));
        }
        E::Fn(_, body) => {
            check("fn_expression");
            compare(source, body, field("body"));
        }
        E::If(cond, yes, no) => {
            check("if_expression");
            compare(source, cond, field("condition"));
            compare(source, yes, field("consequence"));
            compare(source, no, field("alternative"));
        }
        E::Resume(cont, arg) => {
            check("resume_expression");
            compare(source, cont, field("continuation"));
            compare(source, arg, field("argument"));
        }
        E::Perform(_, arg) => {
            check("perform_expression");
            compare(source, arg, field("argument"));
        }
        E::FloatLit(_) => check("float_literal"),
        E::StringLit(_) => check("string_literal"),
        E::IntLit(_) => check("integer_literal"),
        E::BoolLit(_) => check("boolean_literal"),
        E::Var(_) => check("identifier"),
        other => panic!("{source}: unexpected {other:?}"),
    }
}

#[test]
fn grouping_matches_compiler() {
    let mut editor = editor();
    for input in [
        "resume fn y => 2 perform E x",
        "resume (fn y => 2) perform E x y",
        r#"resume fn y => 2.0 fn y => "s""#,
        r#"resume (fn y => 2.0) fn y => "s" .x"#,
        "resume fn y => 2 perform E (x).a y",
        "resume fn y => 2 fn y => (x).a y |> g",
        "f ~resume fn y => 2 resume k perform E (x) y",
        "resume fn y => 2 if a then b x else c.d",
        "~f 2",
        "not g true",
        "f ~1",
        "f not true",
        "f ~g x",
        "(~f) 2",
        "~f.x r.y",
        "f ~r.x",
        "f ~fn y => y z",
        "f not if a then b else c.d",
        "g ~if a then b else c : Int",
        "g ~(if a then b else c : Int) 1",
        "f not if a then b else 1 < 2",
        "a |> f ~fn y => y z",
        "a |> f |> g : T",
        "a orelse b |> c orelse d",
        "(1 < 2) = true",
    ] {
        let source = format!("val x = {input}");
        let tokens = Lexer::new(&source, 0).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let DeclKind::Val(_, expr) = &program.decls[0].kind else {
            panic!("{source}")
        };
        let tree = editor.parse(&source, None).unwrap();
        let root = tree.root_node();
        assert!(!root.has_error(), "{source}: {}", root.to_sexp());
        compare(
            &source,
            expr,
            root.named_child(0)
                .unwrap()
                .child_by_field_name("value")
                .unwrap(),
        );
    }
}

#[test]
fn comparisons_do_not_chain() {
    let source = "val x = 1 < 2 < 3";
    let tokens = Lexer::new(source, 0).tokenize().unwrap();
    let err = Parser::new(tokens).parse_program().unwrap_err();
    assert_eq!((err.span.start, err.span.end), (14, 15));
    assert!(
        editor()
            .parse(source, None)
            .unwrap()
            .root_node()
            .has_error()
    );
}

#[test]
fn open_ended_operands_do_not_restart_outer_chains() {
    let mut editor = editor();
    for (input, rest) in [
        ("g ~if a then b else c : Int", "1"),
        ("f not if a then b else 1 < 2", "< 3"),
        ("1 + fn x => x : Int", "- 2"),
        ("g ~case a of _ => b : Int", "[1]"),
        ("g not handle a with return x => x : Int", "~1"),
        ("perform E if a then b else c : Int", "1"),
        ("resume k fn x => x : Int", "|> f"),
        ("resume fn y => 2 perform E x", ".a"),
        ("resume fn y => 2 perform E ()", "|> f"),
        ("resume fn y => 2 resume k x", "y"),
        ("resume fn y => 2 fn y => ~x", "y"),
        ("resume fn y => 2 perform E []", "y"),
        ("resume fn y => 2 perform E [x] y : T", "z"),
    ] {
        let valid = format!("val f = {input}");
        let tokens = Lexer::new(&valid, 0).tokenize().unwrap();
        Parser::new(tokens).parse_program().unwrap();
        let tree = editor.parse(&valid, None).unwrap();
        assert!(!tree.root_node().has_error(), "editor rejected {valid}");

        let source = format!("{valid} {rest}");
        let tokens = Lexer::new(&source, 0).tokenize().unwrap();
        let err = Parser::new(tokens).parse_program().unwrap_err();
        assert_eq!(err.span.start as usize, valid.len() + 1, "{source}");
        let tree = editor.parse(&source, None).unwrap();
        assert!(tree.root_node().has_error(), "editor accepted {source}");
    }
}

#[test]
fn only_the_first_nested_expression_inherits_closed() {
    let mut parser = editor();
    for argument in [
        "perform E (x@).a y",
        "perform E [x@, f y].a",
        "perform E {a = x@, b = f y}.a",
        "perform E (x@, f y).a",
        "case x@ of _ => f y",
        "handle x@ with return z => f z",
        "if x@ then f y else g y",
        "let in x@ end.a",
        "let val a = x@ in a y end",
        "let local type T = Int in fun f z = x@ end in f y end",
    ] {
        for extra in ["", " y"] {
            let source = format!("val v = resume fn y => 2 {}", argument.replace('@', extra));
            let tokens = Lexer::new(&source, 0).tokenize().unwrap();
            let rust = Parser::new(tokens).parse_program();
            assert_eq!(rust.is_ok(), extra.is_empty(), "{source}: {rust:?}");
            let tree = parser.parse(&source, None).unwrap();
            assert_eq!(tree.root_node().has_error(), rust.is_err(), "{source}");
        }
    }
}

fn check_resume_edit(prefix: &str, suffix: &str, valid: bool) {
    let mut parser = editor();
    let mut old = parser.parse(prefix, None).unwrap();
    // Complete an incomplete operand, or extend a valid operand past its boundary.
    assert_eq!(old.root_node().has_error(), valid, "{prefix}");
    let source = format!("{prefix}{suffix}");
    let tokens = Lexer::new(&source, 0).tokenize().unwrap();
    let result = Parser::new(tokens).parse_program();
    if valid {
        result.unwrap();
    } else {
        assert_eq!(result.unwrap_err().span.start as usize, prefix.len() + 1);
    }
    old.edit(&InputEdit {
        start_byte: prefix.len(),
        old_end_byte: prefix.len(),
        new_end_byte: source.len(),
        start_position: Point::new(0, prefix.len()),
        old_end_position: Point::new(0, prefix.len()),
        new_end_position: Point::new(0, source.len()),
    });
    let fresh = parser.parse(&source, None).unwrap();
    let edited = parser.parse(&source, Some(&old)).unwrap();
    assert_eq!(fresh.root_node().has_error(), !valid, "{source}");
    assert_eq!(fresh.root_node().to_sexp(), edited.root_node().to_sexp());
}

#[test]
fn resume_after_open_continuation_blocks_application() {
    check_resume_edit("val v = resume fn y => 2 perform E x", " y", false);
}

#[test]
fn resume_after_open_continuation_blocks_projection() {
    check_resume_edit(r#"val v = resume fn y => 2.0 fn y => "s""#, " .x", false);
}

#[test]
fn resume_recovers_missing_operand() {
    check_resume_edit("val v = resume fn y => 2 perform E", " x", true);
    check_resume_edit("val v = resume fn y => 2 fn y =>", " y", true);
}

#[test]
fn edited_chains_match_fresh_trees() {
    let mut parser = editor();
    for term in [" x", " |> f"] {
        for n in [16, 32, 64] {
            let chain = format!("f{}", term.repeat(n - 1));
            let mut old = parser.parse(format!("val x = {chain}"), None).unwrap();
            old.edit(&InputEdit {
                start_byte: 8,
                old_end_byte: 8,
                new_end_byte: 9,
                start_position: Point::new(0, 8),
                old_end_position: Point::new(0, 8),
                new_end_position: Point::new(0, 9),
            });
            let source = format!("val x = ~{chain}");
            let fresh = parser.parse(&source, None).unwrap();
            let edited = parser.parse(&source, Some(&old)).unwrap();
            assert!(!fresh.root_node().has_error(), "{source}");
            assert_eq!(
                fresh.root_node().to_sexp(),
                edited.root_node().to_sexp(),
                "{source}"
            );
        }
    }
}
