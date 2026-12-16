//! Ownerless VM fixtures that exercise the native ABI or measure work without
//! public wrappers. File-based tests must use the ordinary hermetic loader.
use hiko_compile::{chunk::CompiledProgram, compiler::Compiler};
use hiko_syntax::{lexer::Lexer, parser::Parser};

pub fn compile_native(source: &str) -> CompiledProgram {
    let tokens = Lexer::new(source, 0).tokenize().expect("lex");
    let program = Parser::new(tokens).parse_program().expect("parse");
    Compiler::compile_with_internal_builtins(program, Default::default())
        .expect("compile")
        .0
}
