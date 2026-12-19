use crate::verify::tests::{empty_program, proto};
use crate::verify::verify_program;
use hiko_compile::chunk::Constant;
use hiko_compile::op::Op;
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
        verify_program(&empty_program(code))
    };
    check(&[Op::Halt as u8]).unwrap();
    let err = check(&[Op::Pop as u8, Op::Halt as u8]).unwrap_err();
    assert_eq!(
        err.message(),
        "main chunk: Pop at offset 6 requires stack depth >= 1, but verifier reached it with depth 0"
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
