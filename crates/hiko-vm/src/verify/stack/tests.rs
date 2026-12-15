use crate::verify::tests::{
    effect_zero, empty_program, one_clause_handler, program_with_effects, proto,
};
use crate::verify::verify_program;
use hiko_compile::chunk::{CompiledProgram, Constant};
use hiko_compile::op::{HANDLER_CLAUSE_PROVIDER, Op};
use std::sync::Arc;

#[test]
fn shallower_join_must_supply_every_operand() {
    // Taken branch arrives first in DFS, with one value; fallthrough pops it.
    let join = [
        Op::True as u8,
        Op::True as u8,
        Op::JumpIfFalse as u8,
        1,
        0,
        Op::Pop as u8,
    ];
    let check = |tail: &[u8]| {
        let code = [join.as_slice(), tail].concat();
        verify_program(&program_with_effects(code, 0, vec![effect_zero()]))
    };
    check(&[Op::Halt as u8]).unwrap();
    let err = check(&[Op::Pop as u8, Op::Halt as u8]).unwrap_err();
    assert_eq!(
        err.message(),
        "main chunk: Pop at offset 6 requires stack depth >= 1, but verifier reached it with depth 0"
    );
    let err = check(&provider_tail(0)).unwrap_err();
    assert!(
        err.message()
            .contains("offset 6 names provider closure slot 0"),
        "{err}"
    );
}

#[test]
fn panic_successor_is_checked_but_never_executed() {
    let mut p = empty_program(vec![Op::Panic as u8, 0, 0]);
    Arc::make_mut(&mut p.main)
        .constants
        .push(Constant::String("stop".into()));
    let err = verify_program(&p).unwrap_err();
    assert!(err.message().contains("control-flow target 3"), "{err}");
    Arc::make_mut(&mut p.main)
        .code
        .extend([Op::Pop as u8, Op::Halt as u8]);
    verify_program(&p).unwrap();
    Arc::make_mut(&mut p.main)
        .code
        .extend([Op::Jump as u8, 255, 255]);
    let err = verify_program(&p).unwrap_err();
    assert!(err.message().contains("control-flow target 7"), "{err}");
}

#[test]
fn empty_main_and_function_entry_depth() {
    let mut p = empty_program(vec![]);
    p.functions = Arc::from([proto(vec![Op::Pop as u8, Op::Return as u8], 2, 0, 2)]);
    verify_program(&p).unwrap();
    Arc::make_mut(&mut p.functions)[0].arity = 1;
    let err = verify_program(&p).unwrap_err();
    assert!(
        err.message()
            .starts_with("function 0: Return at offset 1 requires stack depth"),
        "{err}"
    );
}

#[test]
fn accepts_abort_clause() {
    verify_program(&one_clause_handler(0, 2)).unwrap_or_else(|err| panic!("{err}"));
}

/// Install a provider for effect tag 0, then halt.
fn provider_tail(slot: u8) -> [u8; 9] {
    [
        Op::InstallHandler as u8,
        1,
        0,
        0,
        0,
        HANDLER_CLAUSE_PROVIDER,
        slot,
        0,
        Op::Halt as u8,
    ]
}

fn provider_handler(slot: u8) -> CompiledProgram {
    let mut code = vec![Op::Unit as u8];
    code.extend(provider_tail(slot));
    program_with_effects(code, 0, vec![effect_zero()])
}

#[test]
fn provider_clause_slot_must_be_on_the_stack() {
    verify_program(&provider_handler(0)).unwrap_or_else(|err| panic!("{err}"));
    let err = verify_program(&provider_handler(1)).expect_err("slot 1 is above the stack");
    assert!(
        err.message().contains("provider closure slot 1"),
        "{}",
        err.message()
    );
}

#[test]
fn abort_clause_entry_has_payload_and_continuation_slots() {
    // An abort clause enters with two values: the payload and a Unit
    // continuation slot.
    let err =
        verify_program(&one_clause_handler(0, 3)).expect_err("program should fail verification");
    assert!(
        err.message().contains("Pop at offset 12"),
        "{}",
        err.message()
    );
}
