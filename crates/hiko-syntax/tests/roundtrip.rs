mod common;

use hiko_syntax::lexer::Lexer;
use hiko_syntax::parser::Parser;
use hiko_syntax::pretty::pretty_program;

fn roundtrip(input: &str) -> String {
    let tokens = Lexer::new(input, 0).tokenize().expect("lex error");
    let ast = Parser::new(tokens).parse_program().expect("parse error");
    pretty_program(&ast)
}

fn assert_roundtrip(input: &str) {
    let first = roundtrip(input);
    let second = roundtrip(&first);
    assert_eq!(
        first, second,
        "round-trip failed:\n  input:  {input}\n  first:  {first}\n  second: {second}"
    );
    assert_eq!(
        common::normalized_ast(input),
        common::normalized_ast(&first),
        "printing changed the AST:\n  input:  {input}\n  first:  {first}"
    );
}

// ── Value bindings ───────────────────────────────────────────────────

#[test]
fn rt_val_int() {
    assert_roundtrip("val x = 42");
}

#[test]
fn rt_val_string() {
    assert_roundtrip(r#"val s = "hello""#);
}

#[test]
fn rt_template_keeps_source_text() {
    for src in [
        r#"val s = $"""#,
        r#"val s = $"{staging}/hour={hh}""#,
        r#"val s = $"\x7B{x}\n{{lit}} (* text *)  \"q\"""#,
        r#"val s = f $"{x}" $"b" ^ $"{y}""#,
    ] {
        assert_roundtrip(src);
        assert_eq!(roundtrip(src).trim_end(), src);
    }
}

#[test]
fn rt_val_unit() {
    assert_roundtrip("val u = ()");
}

#[test]
fn rt_val_tuple() {
    assert_roundtrip("val t = (1, 2, 3)");
}

#[test]
fn rt_val_list() {
    assert_roundtrip("val xs = [1, 2, 3]");
}

#[test]
fn rt_val_empty_list() {
    assert_roundtrip("val xs = []");
}

#[test]
fn rt_val_bool() {
    assert_roundtrip("val b = true");
}

#[test]
fn rt_val_rec() {
    assert_roundtrip("val rec f = fn x => x");
}

// ── Functions ────────────────────────────────────────────────────────

#[test]
fn rt_fun_simple() {
    assert_roundtrip("fun add x y = x + y");
}

#[test]
fn rt_fun_clausal() {
    assert_roundtrip("fun f 0 = 1\n  | f n = n * f (n - 1)");
}

#[test]
fn rt_fun_mutual() {
    assert_roundtrip("fun f x = g x\nand g y = f y");
}

// ── Datatypes ────────────────────────────────────────────────────────

#[test]
fn rt_datatype_simple() {
    assert_roundtrip("datatype shape = Circle of float | Rect of float * float");
}

#[test]
fn rt_datatype_param() {
    assert_roundtrip("datatype 'a option = None | Some of 'a");
}

#[test]
fn rt_datatype_multi_param() {
    assert_roundtrip("datatype ('a, 'b) either = Left of 'a | Right of 'b");
}

// ── Type aliases ─────────────────────────────────────────────────────

#[test]
fn rt_type_alias() {
    assert_roundtrip("type point = float * float");
}

#[test]
fn rt_type_arrow() {
    assert_roundtrip("type f = int -> bool");
}

#[test]
fn rt_type_app() {
    assert_roundtrip("type xs = int list");
}

// ── Expressions ──────────────────────────────────────────────────────

#[test]
fn rt_if_expr() {
    assert_roundtrip("val x = if true then 1 else 2");
}

#[test]
fn rt_let_expr() {
    assert_roundtrip("val x = let\n  val a = 1\nin\n  a + 2\nend");
}

#[test]
fn rt_case_expr() {
    assert_roundtrip("val x = case y of\n    0 => 1\n  | n => n");
}

#[test]
fn rt_fn_expr() {
    assert_roundtrip("val f = fn x => x + 1");
}

#[test]
fn rt_cons_expr() {
    assert_roundtrip("val x = 1 :: 2 :: []");
}

#[test]
fn rt_nested_fn() {
    assert_roundtrip("val f = fn x => fn y => x + y");
}

// ── Literals ─────────────────────────────────────────────────────────

#[test]
fn rt_char_lit() {
    assert_roundtrip(r#"val c = #"a""#);
}

#[test]
fn rt_char_escape() {
    assert_roundtrip(r#"val c = #"\n""#);
}

#[test]
fn rt_float_lit() {
    assert_roundtrip("val x = 3.14");
}

#[test]
fn rt_string_escape() {
    assert_roundtrip(r#"val s = "hello\tworld\n""#);
}

#[test]
fn rt_control_chars_stay_escaped() {
    let src = r#"val s = "a\r\0\x01\x7fb" val c = #"\r""#;
    let printed = roundtrip(src);
    assert!(
        !printed.chars().any(|c| c.is_ascii_control() && c != '\n'),
        "raw control character in output: {printed:?}"
    );
    assert!(printed.contains(r#""a\r\0\x01\x7fb""#), "{printed}");
    assert!(printed.contains(r##"#"\r""##), "{printed}");
    assert_roundtrip(src);
}

// ── Operators and precedence ─────────────────────────────────────────

#[test]
fn rt_arith_precedence() {
    assert_roundtrip("val x = 1 + 2 * 3");
}

#[test]
fn rt_float_ops() {
    assert_roundtrip("val x = 1.0 + 2.0 * 3.0");
}

#[test]
fn rt_float_comparison() {
    assert_roundtrip("val b = x < 1.0");
}

#[test]
fn rt_float_comparison_le() {
    assert_roundtrip("val b = x <= 1.0");
}

#[test]
fn rt_float_comparison_gt() {
    assert_roundtrip("val b = x > 1.0");
}

#[test]
fn rt_float_comparison_ge() {
    assert_roundtrip("val b = x >= 1.0");
}

#[test]
fn rt_comparison() {
    assert_roundtrip("val b = x < 10");
}

#[test]
fn rt_mod_op() {
    assert_roundtrip("val r = x mod 3");
}

#[test]
fn rt_orelse_andalso() {
    assert_roundtrip("val b = a orelse b andalso c");
}

#[test]
fn rt_orelse_chain() {
    assert_roundtrip("val b = a orelse b orelse c");
}

#[test]
fn rt_andalso_chain() {
    assert_roundtrip("val b = a andalso b andalso c");
}

#[test]
fn rt_pipeline_chain() {
    assert_roundtrip("val x = a |> f |> g");
}

#[test]
fn rt_pipeline_with_application_rhs() {
    assert_roundtrip("val x = a |> f b");
}

#[test]
fn rt_string_concat() {
    assert_roundtrip(r#"val s = "hello" ^ " " ^ "world""#);
}

#[test]
fn rt_float_magnitudes_keep_exponent_form() {
    for src in [
        "val x = 6.02e23",
        "val x = 1e300",
        "val x = 1e-7",
        "val x = 0.5",
        "val x = 1.0",
        "val x = 123.25",
    ] {
        assert_eq!(roundtrip(src), src);
    }
}

#[test]
fn rt_unary_neg() {
    assert_roundtrip("val x = ~42");
}

#[test]
fn rt_unary_not() {
    assert_roundtrip("val b = not true");
}

#[test]
fn rt_unary_neg_expr() {
    assert_roundtrip("val x = ~(a + b)");
}

#[test]
fn rt_equality() {
    assert_roundtrip("val b = x = 0");
}

#[test]
fn rt_not_equal() {
    assert_roundtrip("val b = x <> 0");
}

// ── Patterns ─────────────────────────────────────────────────────────

#[test]
fn rt_pattern_constructor() {
    assert_roundtrip("fun f (Some x) = x\n  | f None = 0");
}

#[test]
fn rt_pattern_cons() {
    assert_roundtrip("fun f (x :: xs) = x\n  | f [] = 0");
}

#[test]
fn rt_pattern_cons_of_constructor_applications() {
    let src = "fun f (Some x :: M.C y :: xs) = x";
    assert_eq!(roundtrip(src), src);
}

#[test]
fn rt_pattern_wildcard() {
    assert_roundtrip("val _ = 42");
}

#[test]
fn rt_pattern_tuple() {
    assert_roundtrip("val (x, y) = (1, 2)");
}

#[test]
fn rt_pattern_negative() {
    assert_roundtrip("fun f ~1 = true\n  | f _ = false");
}

#[test]
fn rt_pattern_negative_float() {
    assert_roundtrip("fun f ~1.0 = true\n  | f _ = false");
}

#[test]
fn rt_pattern_negative_zero_float() {
    assert_eq!(roundtrip("fun f ~0.0 = true"), "fun f ~0.0 = true");
}

#[test]
fn rt_pattern_char() {
    assert_roundtrip(r#"fun f #"a" = true | f _ = false"#);
}

#[test]
fn rt_pattern_string() {
    assert_roundtrip(r#"fun f "yes" = true | f _ = false"#);
}

#[test]
fn rt_pattern_as() {
    assert_roundtrip("val (x as Some _) = y");
}

#[test]
fn rt_pattern_annotated() {
    assert_roundtrip("val (x : int) = 42");
}

#[test]
fn rt_pattern_list() {
    assert_roundtrip("fun f [x, y] = x + y\n  | f _ = 0");
}

#[test]
fn rt_pattern_nested_cons() {
    assert_roundtrip("fun f (x :: y :: zs) = x\n  | f _ = 0");
}

// ── Declarations ─────────────────────────────────────────────────────

#[test]
fn rt_local() {
    assert_roundtrip("local\n  val x = 1\nin\n  val y = x\nend");
}

#[test]
fn rt_local_multi() {
    assert_roundtrip("local\n  val a = 1\n  val b = 2\nin\n  val c = a + b\nend");
}

#[test]
fn rt_type_alias_param() {
    assert_roundtrip("type 'a box = 'a");
}

#[test]
fn rt_type_alias_multi_param() {
    assert_roundtrip("type ('a, 'b) pair = 'a * 'b");
}

// ── Imports ──────────────────────────────────────────────────────────

#[test]
fn rt_import() {
    assert_roundtrip("import Std.List");
}

#[test]
fn rt_import_nested() {
    assert_roundtrip("import Proj.Net.Client");
}

#[test]
fn rt_signature_simple() {
    assert_roundtrip(
        "signature LIST = sig\n  val fold : ('a * 'b -> 'b) -> 'b -> 'a list -> 'b\nend",
    );
}

#[test]
fn rt_signature_with_type_spec() {
    assert_roundtrip("signature BOX = sig\n  type 'a t\n  val empty : 'a t\nend");
}

#[test]
fn rt_structure_simple() {
    assert_roundtrip("structure List = struct\n  fun fold f acc xs = acc\nend");
}

#[test]
fn rt_structure_with_signature() {
    assert_roundtrip("structure List : LIST = struct\n  fun fold f acc xs = acc\nend");
}

#[test]
fn rt_structure_with_opaque_signature() {
    assert_roundtrip("structure List :> LIST = struct\n  fun fold f acc xs = acc\nend");
}

#[test]
fn rt_qualified_access() {
    assert_roundtrip("val sum = List.fold add 0 xs");
}

#[test]
fn rt_qualified_type_access() {
    assert_roundtrip("val x = (y : Queue.t)");
}

// ── Application with unary operators ─────────────────────────────────

#[test]
fn rt_app_unary_neg() {
    assert_roundtrip("val x = f ~1");
}

#[test]
fn rt_app_not() {
    assert_roundtrip("val x = f not true");
}

#[test]
fn rt_unary_operands_stay_unparenthesized() {
    for src in [
        "val x = ~ ~1",
        "val x = not not true",
        "val x = ~f x",
        "val x = not f x",
        "val x = f ~1",
        "val x = f not true",
        "val x = f ~(g x)",
        "val x = ~fn y => y",
        "val x = not if a then b else c",
        "val x = ~(a + b)",
    ] {
        let expected = src.replace("~ ~", "~~");
        assert_eq!(roundtrip(src), expected, "{src}");
    }
}

#[test]
fn rt_application_heads_stay_unparenthesized() {
    for src in [
        "val x = 0 1",
        "val x = [f] 1",
        "val x = (f, g) 1",
        "val x = perform E x y",
        "val x = resume k v w",
    ] {
        assert_eq!(roundtrip(src), src);
    }
}

#[test]
fn rt_constructor_unary_neg() {
    assert_roundtrip("val x = Some ~1");
}

// ── Type expressions ────────────────────────────────────────────────

#[test]
fn rt_type_nested_arrow() {
    assert_roundtrip("type f = int -> bool -> string");
}

#[test]
fn rt_type_arrow_parens() {
    assert_roundtrip("type f = (int -> bool) -> string");
}

#[test]
fn rt_type_nested_app() {
    assert_roundtrip("type xs = int list list");
}

#[test]
fn rt_type_tuple_in_arrow() {
    assert_roundtrip("type f = int * bool -> string");
}

#[test]
fn rt_type_tyvar() {
    assert_roundtrip("type t = 'a");
}

// ── Expressions ──────────────────────────────────────────────────────

#[test]
fn rt_annotation() {
    assert_roundtrip("val x = (42 : int)");
}

#[test]
fn rt_application_chain() {
    assert_roundtrip("val x = f a b c");
}

#[test]
fn rt_nested_let() {
    assert_roundtrip("val x = let\n  val a = let\n    val b = 1\n  in\n    b\n  end\nin\n  a\nend");
}

#[test]
fn rt_nested_case() {
    assert_roundtrip(
        "val x = case a of\n    0 => case b of\n      0 => 1\n    | _ => 2\n  | _ => 3",
    );
}

#[test]
fn rt_if_nested() {
    assert_roundtrip("val x = if a then if b then 1 else 2 else 3");
}

// ── Complex programs ─────────────────────────────────────────────────

#[test]
fn rt_option_map() {
    let src = "datatype 'a option = None | Some of 'a\nfun map_option f opt = case opt of\n    None => None\n  | Some x => Some (f x)";
    assert_roundtrip(src);
}

#[test]
fn rt_list_map() {
    assert_roundtrip("fun map f xs = case xs of\n    [] => []\n  | x :: xs => f x :: map f xs");
}

#[test]
fn rt_foldl() {
    assert_roundtrip(
        "fun foldl f acc xs = case xs of\n    [] => acc\n  | x :: xs => foldl f (f (acc, x)) xs",
    );
}

#[test]
fn rt_compose() {
    assert_roundtrip("fun compose f g = fn x => f (g x)");
}

#[test]
fn rt_multi_decl_program() {
    let src = "datatype 'a option = None | Some of 'a\nfun id x = x\nval result = id (Some 42)";
    assert_roundtrip(src);
}
