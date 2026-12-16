//! Threaded runtime tests grouped by contract.

mod budgets;
mod io;
mod joins;
mod lifecycle;
#[cfg(all(
    feature = "builtin-filesystem",
    feature = "builtin-path",
    feature = "builtin-stdio",
    feature = "builtin-convert"
))]
mod read_outcomes;
mod scheduling;

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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

/// Compile with Std available: `Result.unwrap_or "err"` shows a
/// `read_text` outcome as its text.
fn compile_reading(source: &str) -> CompiledProgram {
    crate::test_support::compile_source_hermetic(&format!("import Std.Result\n{source}"))
}

fn compile_file(path: &Path) -> CompiledProgram {
    crate::test_support::compile_file_hermetic(path)
}

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "hiko-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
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
