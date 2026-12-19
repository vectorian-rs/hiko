pub fn editor() -> tree_sitter::Parser {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_hiko::LANGUAGE.into())
        .unwrap();
    parser
}
