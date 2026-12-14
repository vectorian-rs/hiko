//! Deterministic work counters for the stack pass only, not wall time.
use crate::verify::tests::{effect_zero, empty_program, program_with_effects};
use crate::verify::{CompiledProgram, VerificationError, verify_program};
use hiko_compile::op::Op;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Counts {
    pub nodes: usize,
    pub peak: usize,
    pub edges: usize,
    // Includes the full abort iterator input even if verification stops early.
    pub clauses: usize,
    pub sweeps: usize,
    pub transfers: usize,
}

thread_local! {
    static COUNTS: Cell<Counts> = Cell::default();
}

pub(super) fn record(update: impl FnOnce(&mut Counts)) {
    let mut counts = COUNTS.get();
    update(&mut counts);
    COUNTS.set(counts);
}

fn measure(program: CompiledProgram, limit: usize) -> Result<(), VerificationError> {
    COUNTS.set(Counts::default());
    let result = verify_program(&program);
    let c = COUNTS.get();
    eprintln!("bytes={} {c:?}", program.main.code.len());
    assert!(
        c.transfers <= limit && c.sweeps <= limit,
        "{c:?}; limit {limit}"
    );
    assert!(c.peak <= c.nodes && c.nodes <= program.main.code.len());
    // At most two ordinary edges per instruction, plus the handler clauses.
    assert!(c.edges <= 2 * (2 * c.nodes + c.transfers) + c.clauses);
    assert!(c.clauses <= 4 * program.main.code.len());
    result
}

#[test]
fn diamond_chain() {
    for n in [256, 512, 1024] {
        for arm in [Op::Not, Op::Pop] {
            let mut code = vec![Op::True as u8; n];
            code.extend([Op::True as u8, Op::JumpIfFalse as u8, 1, 0, arm as u8].repeat(n));
            code.push(Op::Halt as u8);
            measure(empty_program(code), 4 * n + 1).unwrap();
        }
    }
}

#[test]
fn simple_loop() {
    for n in [256, 512, 1024] {
        for last in [Op::Not, Op::True, Op::Pop] {
            let mut code = vec![Op::True as u8; n];
            code.extend(std::iter::repeat_n(Op::Not as u8, n));
            code.extend([last as u8, Op::Jump as u8]);
            code.extend((-(n as i16 + 4)).to_le_bytes());
            let result = measure(empty_program(code), 3 * n + 4);
            if last == Op::Pop {
                let err = result.unwrap_err();
                let prefix = format!(
                    "main chunk: Jump at offset {} reveals a stack-draining cycle",
                    2 * n + 1
                );
                assert!(err.message().starts_with(&prefix), "{err}");
            } else {
                result.unwrap();
            }
        }
    }
}

#[test]
fn independent_loops_and_backward_acyclic_edges() {
    // Jump over a bridge to the loop; on exit jump back to the bridge,
    // which goes on to the next block. Only the loop belongs to a cycle.
    let block = [
        Op::Jump as u8,
        3,
        0,
        Op::Jump as u8,
        7,
        0,
        Op::True as u8,
        Op::JumpIfFalse as u8,
        252,
        255,
        Op::Jump as u8,
        246,
        255,
    ];
    for n in [256, 512, 1024] {
        let mut code = block.repeat(n);
        code.push(Op::Halt as u8);
        measure(empty_program(code), 5 * n + 1).unwrap();
        assert_eq!(COUNTS.get().nodes, 5 * n + 1);
    }
}

#[test]
fn wide_handler_does_not_restart_the_clause_scan() {
    for n in [256_u16, 512, 1024] {
        let mut code = vec![Op::InstallHandler as u8];
        code.extend(n.to_le_bytes());
        for i in 0..n {
            code.extend([0, 0, 0]);
            // Relative to the end of this clause, not the instruction.
            code.extend(((n - i - 1) * 5 + i + 1).to_le_bytes());
        }
        let n = usize::from(n);
        code.extend(std::iter::repeat_n(Op::Halt as u8, n + 1));
        let program = program_with_effects(code, 0, vec![effect_zero()]);
        measure(program, n + 2).unwrap();
        assert_eq!(COUNTS.get().clauses, 4 * n);
    }
}

#[test]
fn distinct_feedback_targets_bound_repeated_sweeps() {
    // A single component: n neutral inner loops, one draining outer loop.
    // Deliberately grow F. This is not a linear case.
    for n in [256, 512, 1024] {
        let mut code = vec![Op::True as u8; n + 1];
        code.extend([Op::True as u8, Op::JumpIfFalse as u8, 252, 255].repeat(n));
        code.extend([Op::Pop as u8, Op::Jump as u8]);
        code.extend((-(4 * n as i16 + 4)).to_le_bytes());
        let err = measure(empty_program(code), n + 1 + (n + 1) * (2 * n + 2)).unwrap_err();
        assert!(err.message().contains("stack-draining cycle"), "{err}");
    }
}

#[test]
fn deep_chain_and_cleanup_fit_a_small_stack() {
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            for terminal in [Op::Halt, Op::Return] {
                let mut code = vec![Op::RemoveHandler as u8; 99_999];
                code.push(terminal as u8);
                let result = measure(empty_program(code), 100_000);
                assert_eq!(result.is_ok(), terminal == Op::Halt);
                assert_eq!(COUNTS.get().peak, 100_000);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
