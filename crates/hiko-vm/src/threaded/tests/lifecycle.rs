use std::sync::Arc;

use super::{compile, compile_file, test_program_path};
use crate::threaded::ThreadedRuntime;

#[test]
fn test_cancel_marks_blocked_child_cancelled() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val child = BuiltinFiber.spawn (fn () => let val _ = BuiltinTime.sleep 999999 in 42 end)\n\
             val _ = BuiltinFiber.cancel child\n\
             val _ = BuiltinStdio.println \"cancelled\"",
    );
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();

    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["cancelled\n"]);
    // The cancelled child was tombstoned, then reaped when the root exited.
    assert_eq!(runtime.table.processes().len(), 1);
    assert!(runtime.table.tombstones().is_empty());
    runtime.check_invariants().unwrap();
}

#[test]
fn test_stdlib_fiber_error_paths() {
    let program = compile_file(&test_program_path("test_fiber_errors.hml"));
    // Same race as the multiworker variant: cancellation must win, so the
    // backend never completes a sleep.
    let io = Arc::new(crate::lifecycle_tests::StuckIoBackend::default());
    let runtime = ThreadedRuntime::new(1).with_io_backend(io.clone());
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let report = runtime.lifecycle_report(pid);
    assert_eq!(report.status, "Done", "failure: {:?}", runtime.failure(pid));
    assert_eq!(report.output, vec!["fiber error tests passed\n"]);
    assert!(report.leftovers.is_empty(), "{report:?}");
    io.assert_all_registered_cancelled();
}

#[test]
fn test_stdlib_fiber_both_and_all_fail_fast() {
    // Real timers: the fibers that do not fail sleep for a minute, so
    // finishing early shows they were cancelled, not waited for.
    let program = compile_file(&test_program_path("test_fiber_fail_fast.hml"));
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    let started = std::time::Instant::now();
    runtime.run_to_completion().unwrap();
    assert!(runtime.failure(pid).is_none(), "{:?}", runtime.failure(pid));
    assert_eq!(
        runtime.table.get_output(pid),
        vec!["fiber fail-fast tests passed\n"]
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "took {:?}",
        started.elapsed()
    );
    runtime.check_invariants().unwrap();
}

#[test]
fn test_fiber_first_does_not_leak_children() {
    // Repeated Fiber.first calls must not accumulate unreaped children.
    // Each iteration spawns 2 children; losers must be reaped via cancel+join.
    let program = compile_file(&test_program_path("test_fiber_no_leak.hml"));
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let status = runtime
        .table
        .processes()
        .get(&pid)
        .map(|process| format!("{:?}", process.status))
        .unwrap_or_else(|| "<missing>".into());
    assert_eq!(status, "Done");
    // After completion, only the root process should remain in the table.
    let remaining = runtime.table.processes().len();
    assert_eq!(
        remaining, 1,
        "expected only root process in table, found {remaining} processes"
    );
}

#[test]
fn test_threaded_root_process_may_finish_with_non_sendable_value() {
    let program = compile("val f = fn () => 1");
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let status = runtime
        .table
        .processes()
        .get(&pid)
        .map(|p| format!("{:?}", p.status))
        .expect("root process should exist");
    assert_eq!(status, "Done");
}

#[test]
fn test_multiworker_cancel_blocked_child() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val child = BuiltinFiber.spawn (fn () => let val _ = BuiltinTime.sleep 999999 in 42 end)\n\
             val _ = BuiltinFiber.cancel child\n\
             val _ = BuiltinStdio.println \"cancelled\"",
    );
    let runtime =
        ThreadedRuntime::new(4).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["cancelled\n"]);
}

#[test]
fn test_multiworker_fiber_first_no_leak() {
    let program = compile_file(&test_program_path("test_fiber_no_leak.hml"));
    let runtime =
        ThreadedRuntime::new(4).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let status = runtime
        .table
        .processes()
        .get(&pid)
        .map(|process| format!("{:?}", process.status))
        .unwrap_or_else(|| "<missing>".into());
    assert_eq!(status, "Done");
    let remaining = runtime.table.processes().len();
    assert_eq!(
        remaining, 1,
        "expected only root process in table, found {remaining} processes"
    );
}

#[test]
fn test_multiworker_fiber_error_paths() {
    let program = compile_file(&test_program_path("test_fiber_errors.hml"));
    // The fixture requires cancellation, not a race with an immediate mock
    // timer, so the backend never completes a sleep.
    let io = Arc::new(crate::lifecycle_tests::StuckIoBackend::default());
    let runtime = ThreadedRuntime::new(4).with_io_backend(io.clone());
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let report = runtime.lifecycle_report(pid);
    assert_eq!(report.status, "Done", "failure: {:?}", runtime.failure(pid));
    assert_eq!(report.output, vec!["fiber error tests passed\n"]);
    assert!(report.leftovers.is_empty(), "{report:?}");
    io.assert_all_registered_cancelled();
}

#[test]
fn test_scope_cancels_unawaited_child() {
    // Parent finishes without awaiting child → child should be cancelled by scope cleanup
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val _ = BuiltinFiber.spawn (fn () => let val _ = BuiltinTime.sleep 999999 in 42 end)\n\
             val _ = BuiltinStdio.println \"parent done\"",
    );
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["parent done\n"]);
    // Only root should remain in processes (child was scope-cancelled and tombstoned)
    assert_eq!(runtime.table.processes().len(), 1);
}

#[test]
fn test_scope_cancels_multiple_unawaited_children() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val _ = BuiltinFiber.spawn (fn () => let val _ = BuiltinTime.sleep 999999 in 1 end)\n\
             val _ = BuiltinFiber.spawn (fn () => let val _ = BuiltinTime.sleep 999999 in 2 end)\n\
             val _ = BuiltinFiber.spawn (fn () => let val _ = BuiltinTime.sleep 999999 in 3 end)\n\
             val _ = BuiltinStdio.println \"done\"",
    );
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["done\n"]);
    assert_eq!(runtime.table.processes().len(), 1);
}

#[test]
fn test_scope_cascades_cancellation() {
    // Parent spawns child, child spawns grandchild; parent exits → both cancelled
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val _ = BuiltinFiber.spawn (fn () =>\n\
               let val _ = BuiltinFiber.spawn (fn () => BuiltinTime.sleep 999999)\n\
               in BuiltinTime.sleep 999999 end)\n\
             val _ = BuiltinStdio.println \"root done\"",
    );
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["root done\n"]);
    assert_eq!(runtime.table.processes().len(), 1);
}

#[test]
fn test_multiworker_scope_cleanup() {
    // Same scope cleanup test but with 4 workers
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val _ = BuiltinFiber.spawn (fn () => let val _ = BuiltinTime.sleep 999999 in 1 end)\n\
             val _ = BuiltinFiber.spawn (fn () => let val _ = BuiltinTime.sleep 999999 in 2 end)\n\
             val _ = BuiltinStdio.println \"done\"",
    );
    let runtime =
        ThreadedRuntime::new(4).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["done\n"]);
    assert_eq!(runtime.table.processes().len(), 1);
}
