#![cfg(feature = "builtin-stdio")]

mod common;

use hiko_vm::{value::Value, vm::VM};

fn check_fanout(left: &str, right: &str, expected: &str) {
    let source = format!(
        r#"import Std.Result
import Std.Stdio
fun left x =
  let val _ = Stdio.println (if x = 37 then "left" else "wrong left input")
  in {left} end
fun right x =
  let val _ = Stdio.println (if x = 37 then "right" else "wrong right input")
  in {right} end
val matched = case Result.validate_fanout left right 37 of
    {expected} => true
  | _ => false"#
    );
    let mut vm = VM::new(common::compile_source_hermetic(&source));
    vm.enable_output_capture();
    vm.run().unwrap();
    assert_eq!(vm.get_output(), ["left\n", "right\n"], "callback trace");
    assert!(
        matches!(vm.get_global("matched"), Some(Value::Bool(true))),
        "expected {expected}"
    );
}

#[test]
fn ok_ok_pairs_values_in_order() {
    check_fanout(
        "Result.Ok (x + 1)",
        "Result.Ok (x * 2)",
        "Result.Ok (38, 74)",
    );
}

#[test]
fn ok_err_keeps_only_right_error() {
    check_fanout(
        "Result.Ok (x + 1)",
        "Result.Err 202",
        "Result.Err (202 :: [])",
    );
}

#[test]
fn err_ok_keeps_only_left_error() {
    check_fanout(
        "Result.Err 101",
        "Result.Ok (x * 2)",
        "Result.Err (101 :: [])",
    );
}

#[test]
fn err_err_accumulates_left_then_right() {
    check_fanout(
        "Result.Err 101",
        "Result.Err 202",
        "Result.Err (101 :: 202 :: [])",
    );
}
