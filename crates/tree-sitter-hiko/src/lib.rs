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

    /// Both parsers accept and reject the same templates. Known gap:
    /// Tree-sitter 0.24 has no reserved words, so it accepts a keyword hole
    /// such as `{if}`, which the compiler rejects.
    #[test]
    fn templates_agree_with_the_compiler_parser() {
        let mut parser = Parser::new();
        parser.set_language(&LANGUAGE.into()).unwrap();
        for (template, valid) in [
            (r#"$"""#, true),
            (r#"$"{staging}/hour={hh}""#, true),
            (r#"$"a (* b  {x_1}\x7B{{c}}\n\"q\"""#, true),
            (r#"$"{ x }""#, false),
            (r#"$"{}""#, false),
            (r#"$"{""#, false),
            (r#"$"}""#, false),
            (r#"$"{X}""#, false),
            (r#"$"{A.x}""#, false),
            (r#"$"\q""#, false),
            (r#"$ "x""#, false),
        ] {
            let source = format!("val s = f {template}");
            let compiler = hiko_syntax::lexer::Lexer::new(&source, 0)
                .tokenize()
                .is_ok_and(|tokens| {
                    hiko_syntax::parser::Parser::new(tokens)
                        .parse_program()
                        .is_ok()
                });
            let tree = parser.parse(&source, None).unwrap();
            assert_eq!(compiler, valid, "compiler: {source}");
            assert_eq!(
                !tree.root_node().has_error(),
                valid,
                "tree-sitter: {source}"
            );
        }
    }
}
