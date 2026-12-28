//! Callback selection through the locked public modules, including skipped bodies.
mod common;

use hiko_vm::{value::Value, vm::VM};

fn program(body: &str) -> VM {
    let source = format!("import Std.Option\nimport Std.Result\n{body}");
    VM::new(common::compile_source_hermetic(&source))
}

fn check(expression: &str, expected: &str) {
    let mut vm = program(&format!(
        "val matched = case {expression} of {expected} => true | _ => false"
    ));
    vm.run().unwrap();
    assert!(
        matches!(vm.get_global("matched"), Some(Value::Bool(true))),
        "expected {expression} to match {expected}"
    );
}

fn check_trap(expression: &str) {
    let mut vm = program(&format!("val _ = {expression}"));
    assert_eq!(vm.run().unwrap_err().message, "division by zero");
}

#[test]
fn flat_map_option_forwards_options_and_skips_none() {
    check(
        "Option.flat_map_option (fn x => Option.Some (x + 1)) (Option.Some 41)",
        "Option.Some 42",
    );
    check(
        "Option.flat_map_option (fn _ => Option.None) (Option.Some 1)",
        "Option.None",
    );
    let call = "Option.flat_map_option (fn _ => Option.Some (1 / 0))";
    check(&format!("{call} Option.None"), "Option.None");
    check_trap(&format!("{call} (Option.Some 0)"));
}

#[test]
fn map_skips_none() {
    check("Option.map (fn _ => 1 / 0) Option.None", "Option.None");
}

#[test]
fn map_option_skips_none() {
    check(
        "Option.map_option (fn _ => 1 / 0) Option.None",
        "Option.None",
    );
}

#[test]
fn bind_preserves_error_without_continuing() {
    check(
        "Result.Err 101 |> Result.bind (fn _ => Result.Ok (1 / 0))",
        "Result.Err 101",
    );
}

#[test]
fn and_then_preserves_error_without_continuing() {
    check(
        "Result.Err 102 |> Result.and_then (fn _ => Result.Ok (1 / 0))",
        "Result.Err 102",
    );
}

#[test]
fn map_err_skips_success() {
    check(
        "Result.Ok 41 |> Result.map_err (fn _ => 1 / 0)",
        "Result.Ok 41",
    );
}

#[test]
fn or_else_preserves_success_without_recovery() {
    check(
        "Result.Ok 42 |> Result.or_else (fn _ => Result.Ok (1 / 0))",
        "Result.Ok 42",
    );
}

#[test]
fn either_runs_only_the_selected_handler() {
    check(
        "Result.either (fn x => x + 4) (fn _ => 1 / 0) (Result.Ok 7)",
        "11",
    );
    let call = "Result.either (fn _ => 1 / 0) (fn x => x + 3)";
    check(&format!("{call} (Result.Err 7)"), "10");
    check_trap(&format!("{call} (Result.Ok 7)"));
}

#[test]
fn ignore_returns_unit_for_plain_values_and_both_results() {
    for input in ["37", "(Result.Ok 1)", "(Result.Err 2)"] {
        let mut vm = program(&format!("val discarded : Unit = Result.ignore {input}"));
        vm.run().unwrap();
        assert!(
            matches!(vm.get_global("discarded"), Some(Value::Unit)),
            "{input}"
        );
    }
}

#[cfg(feature = "builtin-stdio")]
fn check_trace(callbacks: &str, call: &str, expected: &str, trace: &[&str]) {
    let mut vm = program(&format!(
        "import Std.Stdio\n{callbacks}\nval matched = case {call} of {expected} => true | _ => false"
    ));
    vm.enable_output_capture();
    vm.run().unwrap();
    let matched = matches!(vm.get_global("matched"), Some(Value::Bool(true)));
    let output = vm.get_output();
    assert_eq!(output, trace, "{call}: matched {expected} = {matched}");
    assert!(
        matched,
        "expected {call} to match {expected}; trace: {output:?}"
    );
}

#[cfg(feature = "builtin-stdio")]
#[test]
fn compose_passes_the_intermediate_value_and_stops_on_error() {
    let callbacks = r#"
fun second x =
  let val _ = Stdio.println (if x = 21 then "second" else "wrong second input")
  in Result.Ok (x * 2) end
fun first succeed x =
  let val _ = Stdio.println (if x = 20 then "first" else "wrong first input")
  in if succeed then Result.Ok (x + 1) else Result.Err 103 end"#;
    check_trace(
        callbacks,
        "Result.compose (first true) second 20",
        "Result.Ok 42",
        &["first\n", "second\n"],
    );
    check_trace(
        callbacks,
        "Result.compose (first false) second 20",
        "Result.Err 103",
        &["first\n"],
    );
}

#[cfg(feature = "builtin-stdio")]
#[test]
fn fanout_runs_both_in_order_and_keeps_the_left_error() {
    let callbacks = r#"
fun left x =
  let val _ = Stdio.println (if x = 37 then "left" else "wrong left input")
  in Result.Err 101 end
fun right x =
  let val _ = Stdio.println (if x = 37 then "right" else "wrong right input")
  in Result.Err 202 end"#;
    check_trace(
        callbacks,
        "Result.fanout left right 37",
        "Result.Err 101",
        &["left\n", "right\n"],
    );
}
