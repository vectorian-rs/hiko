//! Tree-sitter grammar for the Hiko language.

use tree_sitter_language::LanguageFn;

unsafe extern "C" {
    fn tree_sitter_hiko() -> *const ();
}

/// The Tree-sitter language for Hiko.
pub const LANGUAGE: LanguageFn = unsafe { LanguageFn::from_raw(tree_sitter_hiko) };

/// Tree-sitter language name for Hiko.
pub const LANGUAGE_NAME: &str = "hiko";

/// Syntax highlighting query for Hiko source.
pub const HIGHLIGHTS_QUERY: &str = include_str!("../queries/highlights.scm");

/// Returns the Tree-sitter language name.
pub fn language_name() -> &'static str {
    LANGUAGE_NAME
}

#[cfg(test)]
mod tests {
    use super::LANGUAGE;
    use tree_sitter::Parser;

    #[test]
    fn rejects_bad_record_delimiters_and_field_forms() {
        let mut parser = Parser::new();
        parser.set_language(&LANGUAGE.into()).unwrap();
        for src in [
            "val r = {name = 1,}",
            "val r = {name : 1}",
            "val r = {name}",
            "val r = {Name = 1}",
            "val r = {with = 1}",
            "val x = r.true",
            "val x = r.Name",
            "type R = {name = string}",
        ] {
            assert!(
                parser.parse(src, None).unwrap().root_node().has_error(),
                "{src}"
            );
        }
    }

    #[test]
    fn let_projections_are_postfix_operands() {
        let mut parser = Parser::new();
        parser.set_language(&LANGUAGE.into()).unwrap();
        let input = "effect E of int\n\
                     val a = perform E let val r = {x = 1} in r end.x\n\
                     val b = f not let val r = {x = true} in r end.x\n\
                     val c = resume let val r = {k = cont} in r end.k let val r = {x = 1} in r end.x";
        let tree = parser.parse(input, None).unwrap();
        let root = tree.root_node();
        let sexp = root.to_sexp();
        assert!(!root.has_error(), "{sexp}");
        assert_eq!(
            sexp.matches("(field_projection receiver: (let_expression")
                .count(),
            4,
            "{sexp}"
        );
    }

    #[test]
    fn error_recovery_does_not_read_words_as_record_labels() {
        let mut parser = Parser::new();
        parser.set_language(&LANGUAGE.into()).unwrap();
        let tree = parser.parse("fun f x = ) foo\nval z = 2", None).unwrap();
        let sexp = tree.root_node().to_sexp();
        assert!(!sexp.contains("record_label"), "{sexp}");
    }

    #[test]
    fn loads_grammar_and_parses_hiko() {
        let mut parser = Parser::new();
        parser
            .set_language(&LANGUAGE.into())
            .expect("tree-sitter-hiko language should load");

        let tree = parser
            .parse(
                "structure Option = struct datatype 'a option = None | Some of 'a end",
                None,
            )
            .expect("source should parse");

        assert!(
            !tree.root_node().has_error(),
            "parser produced syntax errors"
        );
    }

    #[test]
    fn templates_and_records_parse_together() {
        let mut parser = Parser::new();
        parser.set_language(&LANGUAGE.into()).unwrap();
        let tree = parser
            .parse(
                r#"val r = {text = $"{{{name}}} (* text *)", (* field comment *) flag = true}
val text = r.text"#,
                None,
            )
            .unwrap();
        let root = tree.root_node();
        let sexp = root.to_sexp();
        assert!(!root.has_error(), "{sexp}");
        assert!(sexp.contains("(record_expression"), "{sexp}");
        assert!(sexp.contains("(template "), "{sexp}");
        assert!(sexp.contains("(field_projection "), "{sexp}");
        assert_eq!(sexp.matches("(comment)").count(), 1, "{sexp}");
    }

    /// Tree-sitter and the compiler lexer give each template the same verdict.
    #[test]
    fn templates_match_the_compiler_lexer() {
        let mut parser = Parser::new();
        parser.set_language(&LANGUAGE.into()).unwrap();
        for (template, valid) in [
            (r#"$"""#, true),
            (r#"$"{staging}/hour={hh}""#, true),
            (r#"$"a (* b  {x_1}\x7B{{c}}\n\"q\"""#, true),
            (r#"$"{iffy}""#, true),
            (r#"$"{ x }""#, false),
            (r#"$"{(* c *)x}""#, false),
            (r#"$"{if}""#, false),
            (r#"$"{}""#, false),
            (r#"$"{""#, false),
            (r#"$"}""#, false),
            (r#"$"{X}""#, false),
            (r#"$"{_x}""#, false),
            (r#"$"{1x}""#, false),
            (r#"$"{x y}""#, false),
            (r#"$"{x}}""#, false),
            (r#"$"{A.x}""#, false),
            (r#"$"\q""#, false),
            (r#"$"abc"#, false),
            (r#"$"{x"#, false),
            (r#"$ "x""#, false),
        ] {
            let source = format!("val s = f {template}");
            let lexes = hiko_syntax::lexer::Lexer::new(&source, 0)
                .tokenize()
                .is_ok();
            let parses = !parser.parse(&source, None).unwrap().root_node().has_error();
            assert_eq!((lexes, parses), (valid, valid), "{source}");
        }
    }
}
