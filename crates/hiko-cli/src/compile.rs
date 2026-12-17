use std::{fs, path::Path, process};

use hiko_compile::{
    chunk::CompiledProgram,
    compiler::{CompileError, Compiler, ModuleLoaderOptions},
};
use hiko_syntax::ast::DeclKind;
use hiko_syntax::lexer::Lexer;
use hiko_syntax::parser::Parser;

use crate::{diagnostics::DiagCtx, policy::check_script_project};

pub(super) struct Compiled {
    pub(super) program: CompiledProgram,
    pub(super) ctx: DiagCtx,
    /// The entry file imports modules. Their spans share its file id, so
    /// they cannot be mapped to positions.
    pub(super) imports: bool,
}

pub(super) fn read_source_or_exit(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("error: cannot read {path}: {e}");
        process::exit(1);
    })
}

pub(super) fn compile_or_exit(path: &str, options: ModuleLoaderOptions) -> Compiled {
    compile_source_or_exit(path, read_source_or_exit(path), options)
}

/// Compile `source` as if it were the contents of `path`.
pub(super) fn compile_source_or_exit(
    path: &str,
    source: String,
    options: ModuleLoaderOptions,
) -> Compiled {
    let ctx = DiagCtx::new(path, source.clone());
    check_script_project(Path::new(path)).unwrap_or_else(|message| {
        ctx.error(&message, None);
        process::exit(1);
    });

    let tokens = Lexer::new(&source, 0).tokenize().unwrap_or_else(|e| {
        ctx.error(&e.message, Some(e.span));
        process::exit(1);
    });
    let program = Parser::new(tokens).parse_program().unwrap_or_else(|e| {
        ctx.error(&e.message, Some(e.span));
        process::exit(1);
    });
    let imports = program.decls.iter().any(|decl| {
        matches!(
            decl.kind,
            DeclKind::Import(_) | DeclKind::ImportWithNames(..)
        )
    });
    let (program, warnings) =
        Compiler::compile_file_with_options(program, Path::new(path), options).unwrap_or_else(
            |e| {
                match &e {
                    CompileError::Type(te) => ctx.error(&te.message, Some(te.span)),
                    CompileError::Codegen(msg) => ctx.error(msg, None),
                }
                process::exit(1);
            },
        );

    for warning in &warnings {
        ctx.warning(&warning.message, Some(warning.span));
    }
    Compiled {
        program,
        ctx,
        imports,
    }
}
