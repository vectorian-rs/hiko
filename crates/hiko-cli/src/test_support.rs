use hiko_compile::compiler::Compiler;
use hiko_syntax::lexer::Lexer;
use hiko_syntax::parser::Parser;

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn compile_program(source: &str) -> hiko_compile::chunk::CompiledProgram {
    let tokens = Lexer::new(source, 0).tokenize().expect("lex");
    let program = Parser::new(tokens).parse_program().expect("parse");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let options = hiko_compile::compiler::ModuleLoaderOptions {
        local_package_root: Some(root.join("libraries")),
        ..Default::default()
    };
    Compiler::compile_file_with_options(program, &root.join("hiko.toml"), options)
        .expect("compile")
        .0
}

pub(super) fn temp_dir(name: &str) -> PathBuf {
    let unique = format!(
        "hiko-cli-{}-{}-{}",
        name,
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let dir = std::env::temp_dir().join(unique);
    fs::create_dir_all(&dir).unwrap();
    dir
}
