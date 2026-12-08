//! Threaded runtime tests grouped by contract.

mod budgets;
mod io;
mod joins;
mod lifecycle;
mod scheduling;

use std::path::{Path, PathBuf};

use hiko_compile::chunk::CompiledProgram;
use hiko_compile::compiler::Compiler;
use hiko_syntax::lexer::Lexer;
use hiko_syntax::parser::Parser;

use super::lifecycle::{Terminations, drain_terminations};
use super::{Ctx, ProcessTable};
use crate::scheduler::FifoScheduler;

fn compile(source: &str) -> CompiledProgram {
    let tokens = Lexer::new(source, 0).tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    let (compiled, _) = Compiler::compile(program).unwrap();
    compiled
}

fn compile_file(path: &Path) -> CompiledProgram {
    crate::test_support::compile_file_hermetic(path)
}

fn test_program_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/run")
        .join(name)
}

/// Run a lifecycle transition against `table` and finish any
/// terminations it queued.
fn with_ctx(table: &ProcessTable, f: impl FnOnce(Ctx<'_>, &mut Terminations)) {
    let scheduler = FifoScheduler::new(1000);
    let io = crate::io_backend::MockIoBackend::new();
    let cx = Ctx {
        table,
        scheduler: &scheduler,
        io: &io,
    };
    let mut terminations = Terminations::new();
    f(cx, &mut terminations);
    drain_terminations(cx, &mut terminations);
}
