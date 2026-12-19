use hiko_syntax::{
    ast::{BinOp, DeclKind, Expr, ExprKind},
    lexer::Lexer,
    parser::Parser,
};
use tree_sitter::{InputEdit, Node, Point};

mod common;
use common::editor;

// Projection receivers are already inside the enclosing application atom.
fn compare(source: &str, expr: &Expr, mut node: Node<'_>) {
    use ExprKind as E;
    if matches!(
        expr.kind,
        E::IntLit(_) | E::BoolLit(_) | E::Var(_) | E::Paren(_) | E::Project(..)
    ) && node.parent().unwrap().kind() != "field_projection"
    {
        node = unwrap_named(source, node, "application_atom");
    }
    let range = expr.span.start as usize..expr.span.end as usize;
    assert_eq!(node.byte_range(), range, "{source}: {}", node.kind());
    let field = |name| {
        node.child_by_field_name(name)
            .unwrap_or_else(|| panic!("{source}: missing {name} in {}", node.kind()))
    };
    let check = |kind: &str| assert_eq!(node.kind(), kind, "{source}: bytes {range:?}");
    match &expr.kind {
        E::App(f, x) => {
            check("application_expression");
            compare(source, f, field("function"));
            let argument = unwrap_named(source, field("argument"), "application_argument");
            compare(source, x, argument);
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
                BinOp::Add | BinOp::Sub => "additive_expression",
                BinOp::Mul | BinOp::Div => "multiplicative_expression",
                BinOp::Andalso => "andalso_expression",
                BinOp::Orelse => "orelse_expression",
                BinOp::Eq | BinOp::Lt => "comparison_expression",
                _ => panic!("unexpected operator {op:?}"),
            });
            compare(source, left, field("left"));
            compare(source, right, field("right"));
        }
        E::Cons(head, tail) => {
            check("cons_expression");
            compare(source, head, field("head"));
            compare(source, tail, field("tail"));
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
        E::IntLit(_) => check("integer_literal"),
        E::BoolLit(_) => check("boolean_literal"),
        E::Var(_) => check("identifier"),
        other => panic!("{source}: unexpected {other:?}"),
    }
}

fn unwrap_named<'a>(source: &str, node: Node<'a>, expected: &str) -> Node<'a> {
    assert_eq!(node.kind(), expected, "{source}");
    assert_eq!(node.child_count(), 1, "{source}");
    let child = node.named_child(0).unwrap();
    assert_eq!(node.byte_range(), child.byte_range(), "{source}");
    child
}

#[test]
fn grouping_matches_compiler() {
    let mut editor = editor();
    for input in [
        "1",
        "f x",
        "a + b * c / d - e :: f :: g",
        "a andalso b andalso c orelse d",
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
fn incomplete_expression_recovers_at_next_declaration() {
    let source = "val x = 1 +\nval y = 2";
    let tree = editor().parse(source, None).unwrap();
    let root = tree.root_node();
    assert!(root.has_error());
    let next = root.named_child(root.named_child_count() - 1).unwrap();
    assert_eq!(next.kind(), "value_declaration");
    assert!(!next.has_error());
    assert_eq!(&source[next.byte_range()], "val y = 2");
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
