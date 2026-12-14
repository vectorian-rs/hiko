use super::*;
use hiko_compile::compiler::Compiler;
use hiko_syntax::lexer::Lexer;
use hiko_syntax::parser::Parser;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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

fn ok_unit_io_result() -> IoResult {
    IoResult::Ok {
        value: crate::sendable::SendableValue::Unit,
        io_bytes: 0,
    }
}

fn ready_unit_child(parent: Pid) -> ChildRecord {
    ChildRecord {
        parent,
        outcome: ChildOutcome::Ok(crate::sendable::SendableValue::Unit),
    }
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

fn group_parent() -> (
    Process,
    Arc<crate::runtime_ops::GroupInbox>,
    Arc<crate::budget::SharedBudget>,
) {
    let mut vm = VM::new(compile("val x = 0"));
    let list =
        crate::builtins::support::alloc_list(&mut vm.heap, vec![Value::Pid(11), Value::Pid(12)])
            .unwrap();
    let admission = crate::runtime_ops::GroupAdmission::read(&mut vm, list).unwrap();
    let group = crate::runtime_ops::JoinGroup::admit(
        admission,
        Pid(10),
        1,
        vm.heap.max_message_bytes(),
        |_| ChildState::Live,
    )
    .unwrap();
    let inbox = group.inbox.clone();
    let budget = vm.join_group_budget().clone();
    vm.stack.push(Value::Unit);
    let mut parent = Process::new(Pid(10), vm, None);
    parent.children.extend([Pid(11), Pid(12)]);
    parent.status = ProcessStatus::Blocked(BlockReason::JoinGroup(1));
    parent.join_group = Some(group);
    (parent, inbox, budget)
}

#[test]
fn bulk_group_notifications_before_and_after_park_resume_exactly_once() {
    for early in 0..=2 {
        let table = ProcessTable::new();
        let (parent, inbox, budget) = group_parent();
        table.live.insert(parent.pid); // owned/in flight, not parked yet
        for &child in &inbox.members {
            table.tombstones.insert(child, ready_unit_child(parent.pid));
            table.group_waiters.insert(child, inbox.clone());
        }
        with_ctx(&table, |cx, terminations| {
            for &child in &inbox.members[..early] {
                notify_group(cx, child, terminations);
                notify_group(cx, child, terminations); // duplicate terminal notice
            }
            park(cx, parent, terminations);
            advance_group(cx, inbox.clone(), terminations); // owner's recheck
            for &child in &inbox.members[early..] {
                notify_group(cx, child, terminations);
            }
            let parent = table.processes.get(&Pid(10)).unwrap();
            assert!(parent.is_runnable());
            assert!(parent.join_group.is_none());
            assert!(parent.children.is_empty());
            drop(parent);
            assert_eq!(cx.scheduler.try_dequeue(), Some(Pid(10)));
            advance_group(cx, inbox.clone(), terminations); // stale generation/inbox wake
            assert_eq!(cx.scheduler.try_dequeue(), None);
        });
        assert!(table.group_waiters.is_empty());
        assert!(table.tombstones.is_empty());
        assert_eq!(budget.used(), 0);
    }
}

#[test]
fn bulk_group_cancellation_between_registration_and_park_releases_everything() {
    let table = ProcessTable::new();
    let (parent, inbox, budget) = group_parent();
    table.live.insert(parent.pid);
    table.pending_cancels.insert(parent.pid);
    for &child in &inbox.members {
        table.tombstones.insert(child, ready_unit_child(parent.pid));
        table.group_waiters.insert(child, inbox.clone());
    }
    with_ctx(&table, |cx, terminations| {
        park(cx, parent, terminations);
    });
    with_ctx(&table, |cx, terminations| {
        advance_group(cx, inbox, terminations);
    });
    assert!(matches!(
        table.processes.get(&Pid(10)).unwrap().status,
        ProcessStatus::Failed(ProcessFailure::Cancelled)
    ));
    assert!(table.group_waiters.is_empty());
    assert!(table.tombstones.is_empty());
    assert!(table.live.is_empty());
    assert_eq!(budget.used(), 0);
}

#[test]
fn test_threaded_single_process() {
    let program =
        compile("import __Builtin.Stdio\nval _ = BuiltinStdio.println \"hello threaded\"");
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["hello threaded\n"]);
    runtime.check_invariants().unwrap();
}

#[test]
fn test_threaded_monitor_does_not_stop_while_root_is_between_slices() {
    // While a slice runs, its process is out of the table. The monitor
    // must not mistake the moment it is put back for "all done".
    let program = compile(
        "import __Builtin.Stdio\n\
             fun loop n = if n = 0 then 0 else loop (n - 1)\n\
             val _ = loop 300000\n\
             val _ = BuiltinStdio.println \"finished\"",
    );
    for _ in 0..20 {
        let runtime = ThreadedRuntime::new(1);
        let pid = runtime.spawn_root(program.clone());
        runtime.run_to_completion().unwrap();
        assert_eq!(runtime.table.get_output(pid), vec!["finished\n"]);
    }
}

#[test]
fn test_threaded_invariants_reject_stale_wait_any_registration() {
    let runtime = ThreadedRuntime::new(1);
    let waiter = runtime.spawn_root(compile("val _ = ()"));
    let child = Pid(999);
    runtime.table.any_waiters.insert(child, vec![waiter]);

    let err = runtime.check_invariants().unwrap_err();
    assert!(err.contains("any_waiters contains unknown child"));
}

#[test]
fn test_wake_any_waiters_removes_missing_waiter_registrations() {
    let table = ProcessTable::new();
    let waiter = Pid(10);
    let child1 = Pid(11);
    let child2 = Pid(12);
    table.any_waiters.insert(child1, vec![waiter]);
    table.any_waiters.insert(child2, vec![waiter]);

    with_ctx(&table, |cx, t| wake_any_waiters(cx, child1, t));

    assert!(!table.any_waiters.contains_key(&child1));
    assert!(
        !table
            .any_waiters
            .get(&child2)
            .is_some_and(|waiters| waiters.contains(&waiter))
    );
}

#[test]
fn test_wake_any_waiters_drops_only_finished_entry_of_non_blocked_live_waiter() {
    let table = ProcessTable::new();
    let waiter = Pid(10);
    let child1 = Pid(11);
    let child2 = Pid(12);
    table.insert(Process::new(waiter, VM::new(compile("val _ = ()")), None));
    table.any_waiters.insert(child1, vec![waiter]);
    table.any_waiters.insert(child2, vec![waiter]);

    with_ctx(&table, |cx, t| wake_any_waiters(cx, child1, t));

    assert!(!table.any_waiters.contains_key(&child1));
    // The waiter is live, so it may register for other children at any
    // moment; only the entry for the finished child is removed.
    assert!(
        table
            .any_waiters
            .get(&child2)
            .is_some_and(|waiters| waiters.contains(&waiter))
    );
}

#[test]
fn test_io_completion_removes_missing_waiter_registrations() {
    let table = ProcessTable::new();
    let pid = Pid(10);
    let token1 = IoToken(1);
    let token2 = IoToken(2);
    table.io_waiters.insert(token1, pid);
    table.io_waiters.insert(token2, pid);

    with_ctx(&table, |cx, _| {
        handle_io_completion(cx, token1, ok_unit_io_result())
    });

    assert!(!table.io_waiters.contains_key(&token1));
    assert!(!table.io_waiters.contains_key(&token2));
}

#[test]
fn test_io_completion_removes_non_blocked_waiter_registrations() {
    let table = ProcessTable::new();
    let pid = Pid(10);
    let token1 = IoToken(1);
    let token2 = IoToken(2);
    table.insert(Process::new(pid, VM::new(compile("val _ = ()")), None));
    table.io_waiters.insert(token1, pid);
    table.io_waiters.insert(token2, pid);

    with_ctx(&table, |cx, _| {
        handle_io_completion(cx, token1, ok_unit_io_result())
    });

    assert!(!table.io_waiters.contains_key(&token1));
    assert!(!table.io_waiters.contains_key(&token2));
    assert!(matches!(
        table
            .processes
            .get(&pid)
            .map(|process| process.is_runnable()),
        Some(true)
    ));
}

#[test]
fn test_wake_join_waiters_removes_missing_waiter_registrations() {
    let table = ProcessTable::new();
    let waiter = Pid(10);
    let child1 = Pid(11);
    let child2 = Pid(12);
    table.waiters.insert(child1, vec![waiter]);
    table.waiters.insert(child2, vec![waiter]);
    table.tombstones.insert(child1, ready_unit_child(waiter));

    with_ctx(&table, |cx, t| wake_join_waiters(cx, child1, t));

    assert!(!table.waiters.contains_key(&child1));
    assert!(
        !table
            .waiters
            .get(&child2)
            .is_some_and(|waiters| waiters.contains(&waiter))
    );
}

/// A late waker for a child the waiter already consumed must not drop
/// the waiter's registration for the child it awaits now. (Found by the
/// 50-run loop: the root's registration vanished and the deadlock safety
/// net failed it.)
#[test]
fn test_late_join_wake_keeps_registration_for_current_child() {
    let table = ProcessTable::new();
    let waiter = Pid(10);
    let old_child = Pid(11);
    let current_child = Pid(12);
    let mut process = Process::new(waiter, VM::new(compile("val _ = ()")), None);
    process.status = ProcessStatus::Blocked(BlockReason::Await {
        child: current_child,
        kind: AwaitKind::Raw,
    });
    table.insert(process);
    table.live.insert(current_child);
    table.waiters.insert(old_child, vec![waiter]);
    table.waiters.insert(current_child, vec![waiter]);
    table.tombstones.insert(old_child, ready_unit_child(waiter));

    with_ctx(&table, |cx, t| wake_join_waiters(cx, old_child, t));

    assert!(!table.waiters.contains_key(&old_child));
    assert_eq!(
        table.waiters.get(&current_child).map(|w| w.clone()),
        Some(vec![waiter])
    );
}

/// Same race for wait_any.
#[test]
fn test_late_wait_any_wake_keeps_registration_for_current_children() {
    let table = ProcessTable::new();
    let waiter = Pid(10);
    let old_child = Pid(11);
    let current_child = Pid(12);
    let mut process = Process::new(waiter, VM::new(compile("val _ = ()")), None);
    process.status = ProcessStatus::Blocked(BlockReason::WaitAny(vec![current_child]));
    table.insert(process);
    table.live.insert(current_child);
    table.any_waiters.insert(old_child, vec![waiter]);
    table.any_waiters.insert(current_child, vec![waiter]);

    with_ctx(&table, |cx, t| wake_any_waiters(cx, old_child, t));

    assert!(!table.any_waiters.contains_key(&old_child));
    assert_eq!(
        table.any_waiters.get(&current_child).map(|w| w.clone()),
        Some(vec![waiter])
    );
}

#[test]
fn test_wake_join_waiters_drops_only_finished_entry_of_non_blocked_live_waiter() {
    let table = ProcessTable::new();
    let waiter = Pid(10);
    let child1 = Pid(11);
    let child2 = Pid(12);
    table.insert(Process::new(waiter, VM::new(compile("val _ = ()")), None));
    table.waiters.insert(child1, vec![waiter]);
    table.waiters.insert(child2, vec![waiter]);
    table.tombstones.insert(child1, ready_unit_child(waiter));

    with_ctx(&table, |cx, t| wake_join_waiters(cx, child1, t));

    assert!(!table.waiters.contains_key(&child1));
    // The waiter is live, so it may register for other children at any
    // moment; only the entry for the finished child is removed.
    assert!(
        table
            .waiters
            .get(&child2)
            .is_some_and(|waiters| waiters.contains(&waiter))
    );
}

#[test]
fn test_threaded_zero_workers_clamps_to_one() {
    let program =
        compile("import __Builtin.Stdio\nval _ = BuiltinStdio.println \"hello threaded\"");
    let runtime = ThreadedRuntime::new(0);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["hello threaded\n"]);
}

#[test]
fn test_threaded_spawn_await() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             val child = BuiltinFiber.spawn (fn () => 42)\n\
             val result = BuiltinFiber.await child\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string result)",
    );
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["42\n"]);
}

/// Children that capture the same list share one serialization of it
/// in the parent; each still gets its own copy.
#[test]
fn test_threaded_children_capturing_the_same_list() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             fun range (n, acc) = if n = 0 then acc else range (n - 1, n :: acc)\n\
             fun sum (xs, acc : Int) = case xs of [] => acc | x :: r => sum (r, acc + x)\n\
             fun run () =\n\
               let\n\
                 val xs = range (1000, [])\n\
                 val ys = range (10, [])\n\
                 val a = BuiltinFiber.spawn (fn () => sum (xs, 0))\n\
                 val b = BuiltinFiber.spawn (fn () => sum (xs, 1))\n\
                 val c = BuiltinFiber.spawn (fn () => sum (ys, 0))\n\
               in\n\
                 (BuiltinFiber.await a, BuiltinFiber.await b, BuiltinFiber.await c)\n\
               end\n\
             val (a, b, c) = run ()\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string a ^ \" \" ^ BuiltinInt.to_string b ^ \" \" ^ BuiltinInt.to_string c)",
    );
    let runtime = ThreadedRuntime::new(2);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    assert_eq!(runtime.table.get_output(pid), vec!["500500 500501 55\n"]);
}

#[test]
fn test_threaded_many_processes() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             fun make n = BuiltinFiber.spawn (fn () => n * 2)\n\
             val c1 = make 1\n\
             val c2 = make 2\n\
             val c3 = make 3\n\
             val c4 = make 4\n\
             val c5 = make 5\n\
             val r1 = BuiltinFiber.await c1\n\
             val r2 = BuiltinFiber.await c2\n\
             val r3 = BuiltinFiber.await c3\n\
             val r4 = BuiltinFiber.await c4\n\
             val r5 = BuiltinFiber.await c5\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string (r1 + r2 + r3 + r4 + r5))",
    );
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["30\n"]);
}

#[test]
fn test_async_sleep() {
    // sleep builtin suspends the process via MockIoBackend (deterministic)
    let program = compile(
        "import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val _ = BuiltinTime.sleep 999999\n\
             val _ = BuiltinStdio.println \"after sleep\"",
    );
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["after sleep\n"]);
}

struct FailingIoBackend;

impl IoBackend for FailingIoBackend {
    fn register(
        &self,
        _token: crate::io_backend::IoToken,
        _request: crate::io_backend::IoRequest,
    ) -> Result<(), String> {
        Err("backend offline".into())
    }

    fn poll(&self) -> Vec<(crate::io_backend::IoToken, crate::io_backend::IoResult)> {
        Vec::new()
    }
}

#[test]
fn test_threaded_io_register_failure_fails_process() {
    let program = compile("import __Builtin.Time\nval _ = BuiltinTime.sleep 1");
    let runtime = ThreadedRuntime::new(1).with_io_backend(Arc::new(FailingIoBackend));
    let pid = runtime.spawn_root(program);

    runtime.run_to_completion().unwrap();

    let process = runtime.table.processes.get(&pid).unwrap();
    match &process.status {
        ProcessStatus::Failed(ProcessFailure::RuntimeError(message)) => {
            assert!(message.contains("backend offline"));
        }
        other => panic!("expected backend failure, got {other:?}"),
    }
    assert!(runtime.table.io_waiters.is_empty());
}

#[test]
fn test_mock_backend_concurrent_sleep() {
    // Two child processes sleeping via MockIoBackend (instant, deterministic)
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val a = BuiltinFiber.spawn (fn () => BuiltinTime.sleep 999999)\n\
             val b = BuiltinFiber.spawn (fn () => BuiltinTime.sleep 999999)\n\
             val _ = BuiltinFiber.await a\n\
             val _ = BuiltinFiber.await b\n\
             val _ = BuiltinStdio.println \"both done\"",
    );
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["both done\n"]);
}

#[test]
fn test_wait_any_returns_only_completed_child_pid() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             val slow = BuiltinFiber.spawn (fn () => let val _ = BuiltinTime.sleep 999999 in 10 end)\n\
             val fast = BuiltinFiber.spawn (fn () => 20)\n\
             val winner = BuiltinFiber.wait_any [slow, fast]\n\
             val result = BuiltinFiber.await winner\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string result)",
    );
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["20\n"]);
}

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
    assert_eq!(runtime.table.processes.len(), 1);
    assert!(runtime.table.tombstones.is_empty());
    runtime.check_invariants().unwrap();
}

#[test]
fn test_stdlib_fiber_module() {
    let program = compile_file(&test_program_path("test_fiber.hml"));
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    let status = runtime
        .table
        .processes
        .get(&pid)
        .map(|process| format!("{:?}", process.status))
        .unwrap_or_else(|| "<missing>".into());
    assert_eq!(status, "Done");
    assert_eq!(output, vec!["fiber tests passed\n"]);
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

/// A directory read resumes the fiber with a typed operational error.
#[cfg(unix)]
#[test]
fn test_join_on_child_preserves_ordinary_io_error() {
    let program = compile_file(&test_program_path("test_fiber_io_failure.hml"));
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    assert!(runtime.failure(pid).is_none(), "{:?}", runtime.failure(pid));
    assert_eq!(runtime.table.get_output(pid), vec!["err\n"]);
    runtime.check_invariants().unwrap();
}

#[test]
fn test_child_fuel_exhaustion_exhausts_the_tree() {
    let program = compile_file(&test_program_path("test_fiber_fuel.hml"));
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.new_pid();
    let mut vm = VM::new(program);
    vm.enable_output_capture();
    vm.set_fuel(2_500);
    let process = Process::new(pid, vm, None);
    runtime.table.insert(process);
    runtime.scheduler.enqueue(pid);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    let status = runtime
        .table
        .processes
        .get(&pid)
        .map(|process| format!("{:?}", process.status))
        .unwrap_or_else(|| "<missing>".into());
    assert_eq!(status, "Failed(FuelExhausted)");
    assert!(output.is_empty(), "{output:?}");
}

#[test]
fn test_stdlib_fiber_reports_child_heap_limit() {
    let program = compile_file(&test_program_path("test_fiber_heap.hml"));
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.new_pid();
    let mut vm = VM::new(program);
    vm.enable_output_capture();
    // Room, with a wide margin, for the Std modules the parent imports,
    // but not for the child's 2000-cell list.
    vm.set_max_heap(1000);
    let process = Process::new(pid, vm, None);
    runtime.table.insert(process);
    runtime.scheduler.enqueue(pid);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    let status = runtime
        .table
        .processes
        .get(&pid)
        .map(|process| format!("{:?}", process.status))
        .unwrap_or_else(|| "<missing>".into());
    assert_eq!(status, "Done");
    assert_eq!(output, vec!["fiber heap tests passed\n"]);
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
        .processes
        .get(&pid)
        .map(|process| format!("{:?}", process.status))
        .unwrap_or_else(|| "<missing>".into());
    assert_eq!(status, "Done");
    // After completion, only the root process should remain in the table.
    let remaining = runtime.table.processes.len();
    assert_eq!(
        remaining, 1,
        "expected only root process in table, found {remaining} processes"
    );
}

#[test]
fn test_async_read_file() {
    // read_file should work asynchronously in threaded runtime
    let path = temp_path("async-read-file");
    let path_str = path.to_string_lossy();
    let program = compile_reading(&format!(
        "import __Builtin.Filesystem\n\
             import __Builtin.Stdio\n\
             val _ = BuiltinFilesystem.write_text (\"{path_str}\", \"hello async\")\n\
             val contents = BuiltinFilesystem.read_text \"{path_str}\"\n\
             val _ = BuiltinStdio.println (Result.unwrap_or \"err\" contents)\n\
             val _ = BuiltinFilesystem.remove \"{path_str}\"",
    ));
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["hello async\n"]);
}

#[test]
fn test_async_read_file_respects_io_limit() {
    let root = temp_path("async-read-file-io-limit");
    let data = root.join("data.txt");
    let root_str = root.to_string_lossy();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&data, "hello").unwrap();

    let program =
        compile("import __Builtin.Filesystem\nval _ = BuiltinFilesystem.read_text \"data.txt\"");
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.new_pid();
    let mut vm = VM::new(program);
    vm.enable_output_capture();
    vm.set_async_io(true);
    vm.set_fs_root(root_str.to_string());
    vm.set_max_io_bytes(4);
    let process = Process::new(pid, vm, None);
    runtime.table.insert(process);
    runtime.scheduler.enqueue(pid);

    runtime.run_to_completion().unwrap();

    let process = runtime
        .table
        .processes
        .get(&pid)
        .expect("root process missing");
    match &process.status {
        ProcessStatus::Failed(ProcessFailure::RuntimeError(message)) => {
            assert!(message.starts_with("io limit exceeded:"));
        }
        other => panic!("expected io limit failure, got {other:?}"),
    }

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn test_double_await_fails() {
    // Second await on the same child should fail (result consumed)
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             val child = BuiltinFiber.spawn (fn () => 42)\n\
             val r1 = BuiltinFiber.await child\n\
             val r2 = BuiltinFiber.await child\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string (r1 + r2))",
    );
    let runtime = ThreadedRuntime::new(1);
    let _pid = runtime.spawn_root(program);
    let result = runtime.run_to_completion();
    // The process should fail — either the second await errors or the parent fails
    assert!(
        result.is_err()
            || runtime
                .table
                .processes
                .iter()
                .any(|p| matches!(p.status, ProcessStatus::Failed(_)))
    );
}

#[test]
fn test_async_read_file_with_fs_root() {
    // Async read_file should use the validated path, not the raw input
    let root = temp_path("async-root-test");
    let data = root.join("data.txt");
    let data_str = data.to_string_lossy();
    let root_str = root.to_string_lossy();
    let program = compile_reading(&format!(
        "import __Builtin.Filesystem\n\
             import __Builtin.Stdio\n\
             val _ = BuiltinFilesystem.write_text (\"{data_str}\", \"rooted\")\n\
             val contents = BuiltinFilesystem.read_text \"data.txt\"\n\
             val _ = BuiltinStdio.println (Result.unwrap_or \"err\" contents)\n\
             val _ = BuiltinFilesystem.remove \"{data_str}\"",
    ));
    // Set up the directory
    let _ = std::fs::create_dir_all(&root);
    let _ = std::fs::write(&data, "rooted");

    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.new_pid();
    let mut vm = VM::new(program);
    vm.enable_output_capture();
    vm.set_async_io(true);
    vm.set_fs_root(root_str.to_string());
    let process = Process::new(pid, vm, None);
    runtime.table.insert(process);
    runtime.scheduler.enqueue(pid);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["rooted\n"]);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn test_child_process_keeps_parent_fs_root() {
    // A child uses the parent's filesystem policy and its open directory
    // capabilities: a path inside the root works, one outside does not.
    let root = temp_path("child-root-test");
    let _ = std::fs::create_dir_all(&root);
    let _ = std::fs::write(root.join("data.txt"), "rooted");
    let outside = temp_path("child-root-outside.txt");
    let _ = std::fs::write(&outside, "secret");
    let run = |source: &str| {
        let runtime = ThreadedRuntime::new(2);
        let pid = runtime.new_pid();
        let mut vm = VM::new(compile_reading(source));
        vm.enable_output_capture();
        vm.set_async_io(true);
        vm.set_fs_root(root.to_string_lossy().to_string());
        runtime.table.insert(Process::new(pid, vm, None));
        runtime.scheduler.enqueue(pid);
        let result = runtime.run_to_completion();
        let failed = result.is_err()
            || runtime
                .table
                .processes
                .iter()
                .any(|p| matches!(p.status, ProcessStatus::Failed(_)));
        (runtime.table.get_output(pid), failed)
    };

    let (output, failed) = run("import __Builtin.Fiber\n\
             import __Builtin.Filesystem\n\
             import __Builtin.Stdio\n\
             val child = BuiltinFiber.spawn (fn () => BuiltinFilesystem.read_text \"data.txt\")\n\
             val _ = BuiltinStdio.println (Result.unwrap_or \"err\" (BuiltinFiber.await child))");
    assert!(!failed);
    assert_eq!(output, vec!["rooted\n"]);

    let (output, failed) = run(&format!(
        "import __Builtin.Fiber\n\
             import __Builtin.Filesystem\n\
             import __Builtin.Stdio\n\
             val child = BuiltinFiber.spawn (fn () => BuiltinFilesystem.read_text \"{}\")\n\
             val _ = BuiltinStdio.println (Result.unwrap_or \"err\" (BuiltinFiber.await child))",
        outside.to_string_lossy()
    ));
    assert!(failed, "reading outside the root must fail in a child");
    assert!(output.is_empty(), "got {output:?}");

    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_file(outside);
}

/// Local HTTP server that answers every request with `body` after
/// `delay`, handling each connection on its own thread.
#[cfg(feature = "builtin-http")]
fn delayed_http_server(delay: std::time::Duration, body: &'static str) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            std::thread::spawn(move || {
                let mut request = [0u8; 1024];
                let _ = stream.read(&mut request);
                std::thread::sleep(delay);
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    format!("http://{addr}/")
}

/// Program for the pool-fairness tests: `slow_count` requests to
/// `slow_url`, then a `sleep 10` and one request to `fast_url`, each of
/// which prints how long it took in milliseconds.
#[cfg(feature = "builtin-http")]
fn pool_fairness_program(slow_url: &str, slow_count: usize, fast_url: &str) -> CompiledProgram {
    let slows = (0..slow_count)
        .map(|_| format!("BuiltinFiber.spawn (fn () => BuiltinHttp.get {slow_url:?})"))
        .collect::<Vec<_>>()
        .join(", ");
    compile(&format!(
        "import __Builtin.Fiber\n\
             import __Builtin.Http\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             val slows = [{slows}]\n\
             val sleeper = BuiltinFiber.spawn (fn () =>\n\
               let val a = BuiltinTime.monotonic_ms () val _ = BuiltinTime.sleep 10 in BuiltinTime.monotonic_ms () - a end)\n\
             val fast = BuiltinFiber.spawn (fn () =>\n\
               let val a = BuiltinTime.monotonic_ms () val _ = BuiltinHttp.get {fast_url:?} in BuiltinTime.monotonic_ms () - a end)\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string (BuiltinFiber.await sleeper))\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string (BuiltinFiber.await fast))"
    ))
}

#[cfg(feature = "builtin-http")]
fn http_test_vm(program: CompiledProgram) -> crate::builder::VMBuilder {
    crate::builder::VMBuilder::new(program)
        .with_core()
        .register_builtin_name("spawn")
        .register_builtin_name("await_process")
        // `import __Builtin.Http` aliases every member, so the raw
        // globals must exist even though only `http_get` is called
        // (and only it gets an allowed host).
        .register_builtin_name("http")
        .register_builtin_name("http_json")
        .register_builtin_name("http_msgpack")
        .register_builtin_name("http_bytes")
        .allow_http_builtin("http_get", vec!["127.0.0.1".to_string()])
}

#[cfg(feature = "builtin-http")]
#[test]
fn test_slow_io_does_not_delay_sleep_or_fast_requests() {
    let slow_url = delayed_http_server(std::time::Duration::from_secs(2), "slow");
    let fast_url = delayed_http_server(std::time::Duration::ZERO, "fast");
    let vm = http_test_vm(pool_fairness_program(&slow_url, 8, &fast_url)).build();
    let runtime = ThreadedRuntime::new(1).with_io_backend(Arc::new(ThreadPoolIoBackend::new(4)));
    let pid = runtime.spawn_root_vm(vm);
    runtime.run_to_completion().unwrap();

    let output = runtime.table.get_output(pid);
    let sleep_ms: u64 = output[0].trim().parse().unwrap();
    let fast_ms: u64 = output[1].trim().parse().unwrap();
    eprintln!("sleep 10 took {sleep_ms}ms, fast request took {fast_ms}ms");
    // Blocked behind the slow requests, either would take 2,000ms. The
    // bounds leave room for slow, shared CI runners (a macOS runner took
    // 77ms for the sleep) without hiding that.
    assert!(sleep_ms <= 500, "sleep 10 took {sleep_ms}ms");
    assert!(fast_ms <= 500, "fast request took {fast_ms}ms");
}

/// `count` spawned `http_get url` children, then await each one's result
/// so a failed child does not fail the root.
#[cfg(feature = "builtin-http")]
fn spawn_and_join_program(
    url: &str,
    count: usize,
    prelude: &str,
    epilogue: &str,
) -> CompiledProgram {
    let mut source = String::from(
        "import __Builtin.Fiber\n\
             import __Builtin.Http\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n",
    );
    source.push_str(prelude);
    for i in 0..count {
        source.push_str(&format!(
            "val c{i} = BuiltinFiber.spawn (fn () => BuiltinHttp.get {url:?})\n"
        ));
    }
    for i in 0..count {
        source.push_str(&format!("val _ = BuiltinFiber.await_result c{i}\n"));
    }
    source.push_str(epilogue);
    compile(&source)
}

#[cfg(feature = "builtin-http")]
#[test]
fn test_http_timeout_counts_time_spent_queued() {
    // Two requests may run at once; four more queue behind 2s responses.
    // Every request must end within its 500ms timeout of being issued.
    let slow_url = delayed_http_server(std::time::Duration::from_secs(2), "slow");
    let program = spawn_and_join_program(&slow_url, 6, "", "");
    let vm = http_test_vm(program)
        .register_builtin_name("await_process_result")
        .http_timeout_ms(500)
        .max_concurrent_io(2)
        .build();
    let runtime = ThreadedRuntime::new(1).with_io_backend(Arc::new(ThreadPoolIoBackend::new(4)));
    let pid = runtime.spawn_root_vm(vm);

    let started = std::time::Instant::now();
    runtime.run_to_completion().unwrap();
    let elapsed = started.elapsed();

    assert!(runtime.failure(pid).is_none(), "{:?}", runtime.failure(pid));
    assert!(
        elapsed >= std::time::Duration::from_millis(450)
            && elapsed <= std::time::Duration::from_millis(800),
        "requests ended after {elapsed:?}"
    );
}

#[cfg(feature = "builtin-http")]
#[test]
fn test_process_tree_over_io_limit_waits_while_others_proceed() {
    let slow_url = delayed_http_server(std::time::Duration::from_millis(500), "slow");
    let fast_url = delayed_http_server(std::time::Duration::ZERO, "fast");

    // Tree A may run two requests at once, so its six take three rounds.
    let busy = spawn_and_join_program(
        &slow_url,
        6,
        "val t0 = BuiltinTime.monotonic_ms ()\n",
        "val _ = BuiltinStdio.println (BuiltinInt.to_string (BuiltinTime.monotonic_ms () - t0))",
    );
    let busy_vm = http_test_vm(busy)
        .register_builtin_name("await_process_result")
        .max_concurrent_io(2)
        .build();
    // Tree B starts its request once A's are queued.
    let other = compile(&format!(
        "import __Builtin.Http\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             val _ = BuiltinTime.sleep 100\n\
             val a = BuiltinTime.monotonic_ms ()\n\
             val _ = BuiltinHttp.get {fast_url:?}\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string (BuiltinTime.monotonic_ms () - a))"
    ));
    let other_vm = http_test_vm(other).build();

    let runtime = ThreadedRuntime::new(1).with_io_backend(Arc::new(ThreadPoolIoBackend::new(4)));
    let busy_pid = runtime.spawn_root_vm(busy_vm);
    let other_pid = runtime.spawn_root_vm(other_vm);
    runtime.run_to_completion().unwrap();

    let busy_ms: u64 = runtime.table.get_output(busy_pid)[0]
        .trim()
        .parse()
        .unwrap();
    let other_ms: u64 = runtime.table.get_output(other_pid)[0]
        .trim()
        .parse()
        .unwrap();
    assert!(
        busy_ms >= 1400,
        "tree A ran more than two at once: {busy_ms}ms"
    );
    assert!(other_ms <= 100, "tree B waited {other_ms}ms");
}

#[cfg(feature = "builtin-http")]
#[test]
fn test_http_timeout_does_not_block_other_processes() {
    // A server that accepts the connection and never answers.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(4));
        drop(stream);
    });

    // With one VM worker, the second process can only run before the
    // HTTP timeout if the pending request does not occupy that worker.
    let program = compile(&format!(
        "import __Builtin.Fiber\n\
             import __Builtin.Http\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             val t0 = BuiltinTime.monotonic_ms ()\n\
             val slow = BuiltinFiber.spawn (fn () => BuiltinHttp.get \"http://{addr}/\")\n\
             val counter = BuiltinFiber.spawn (fn () => BuiltinTime.monotonic_ms ())\n\
             val t_counter = BuiltinFiber.await counter\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string (t_counter - t0))\n\
             val _ = BuiltinFiber.await slow"
    ));
    let vm = crate::builder::VMBuilder::new(program)
        .with_core()
        .register_builtin_name("spawn")
        .register_builtin_name("await_process")
        // See `http_test_vm`: `import __Builtin.Http` needs every raw
        // http global defined, though only `http_get` is called.
        .register_builtin_name("http")
        .register_builtin_name("http_json")
        .register_builtin_name("http_msgpack")
        .register_builtin_name("http_bytes")
        .allow_http_builtin("http_get", vec!["127.0.0.1".to_string()])
        .http_timeout_ms(1000)
        .build();
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root_vm(vm);

    let started = std::time::Instant::now();
    runtime.run_to_completion().unwrap();
    let elapsed = started.elapsed();

    let failure = runtime
        .failure(pid)
        .expect("root fails when http_get times out");
    let failure = format!("{failure:?}");
    assert!(failure.contains("http_get: http: timeout"), "{failure}");
    assert!(
        elapsed >= std::time::Duration::from_millis(900)
            && elapsed <= std::time::Duration::from_secs(2),
        "timeout took {elapsed:?}"
    );
    let output = runtime.table.get_output(pid);
    let counter_ms: u64 = output[0].trim().parse().unwrap();
    assert!(counter_ms < 900, "second process ran after {counter_ms}ms");
    server.join().unwrap();
}

#[test]
fn test_concurrent_async_http() {
    // Multiple spawned processes doing http_get via MockIoBackend
    let program = compile_reading(
        "import __Builtin.Fiber\n\
             import __Builtin.Http\n\
             import __Builtin.Stdio\n\
             val a = BuiltinFiber.spawn (fn () => BuiltinHttp.get \"http://a.test\")\n\
             val b = BuiltinFiber.spawn (fn () => BuiltinHttp.get \"http://b.test\")\n\
             val c = BuiltinFiber.spawn (fn () => BuiltinHttp.get \"http://c.test\")\n\
             val body_a = case BuiltinFiber.await a of Result.Ok (_, _, s) => s | Result.Err _ => \"error\"\n\
             val body_b = case BuiltinFiber.await b of Result.Ok (_, _, s) => s | Result.Err _ => \"error\"\n\
             val body_c = case BuiltinFiber.await c of Result.Ok (_, _, s) => s | Result.Err _ => \"error\"\n\
             val _ = BuiltinStdio.println body_a\n\
             val _ = BuiltinStdio.println body_b\n\
             val _ = BuiltinStdio.println body_c",
    );
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output.len(), 3);
    assert!(output[0].contains("mock response from http://a.test"));
    assert!(output[1].contains("mock response from http://b.test"));
    assert!(output[2].contains("mock response from http://c.test"));
}

#[test]
fn test_mock_backend_sleep() {
    // MockIoBackend completes sleep immediately
    let program = compile(
        "import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val _ = BuiltinTime.sleep 999999\n\
             val _ = BuiltinStdio.println \"instant\"",
    );
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["instant\n"]);
}

#[test]
fn test_threaded_root_process_may_finish_with_non_sendable_value() {
    let program = compile("val f = fn () => 1");
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let status = runtime
        .table
        .processes
        .get(&pid)
        .map(|p| format!("{:?}", p.status))
        .expect("root process should exist");
    assert_eq!(status, "Done");
}

#[test]
fn test_threaded_reaps_finished_child_after_await() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             val child = BuiltinFiber.spawn (fn () => 42)\n\
             val result = BuiltinFiber.await child\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string result)",
    );
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();

    assert_eq!(runtime.table.processes.len(), 1);
    assert!(runtime.table.processes.contains_key(&pid));
}

#[test]
fn test_threaded_reaps_failed_child_after_await() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Testing\n\
             val child = BuiltinFiber.spawn (fn () => BuiltinTesting.panic \"boom\")\n\
             val _ = BuiltinFiber.await child",
    );
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();

    assert_eq!(runtime.table.processes.len(), 1);
    let status = runtime
        .table
        .processes
        .get(&pid)
        .map(|p| format!("{:?}", p.status))
        .expect("root process should exist");
    assert!(status.contains("Failed"));
}

// --- Multi-worker tests: exercise concurrent scheduling and race-fix paths ---

#[test]
fn test_multiworker_spawn_await() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             val child = BuiltinFiber.spawn (fn () => 42)\n\
             val result = BuiltinFiber.await child\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string result)",
    );
    let runtime = ThreadedRuntime::new(4);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["42\n"]);
}

#[test]
fn test_multiworker_many_children() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             fun make n = BuiltinFiber.spawn (fn () => n * 2)\n\
             val c1 = make 1\n\
             val c2 = make 2\n\
             val c3 = make 3\n\
             val c4 = make 4\n\
             val c5 = make 5\n\
             val r1 = BuiltinFiber.await c1\n\
             val r2 = BuiltinFiber.await c2\n\
             val r3 = BuiltinFiber.await c3\n\
             val r4 = BuiltinFiber.await c4\n\
             val r5 = BuiltinFiber.await c5\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string (r1 + r2 + r3 + r4 + r5))",
    );
    let runtime = ThreadedRuntime::new(4);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["30\n"]);
}

#[test]
fn test_multiworker_wait_any_returns_leftmost_completed_child() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             val left = BuiltinFiber.spawn (fn () => 10)\n\
             val right = BuiltinFiber.spawn (fn () => 20)\n\
             val winner = BuiltinFiber.wait_any [left, right]\n\
             val result = BuiltinFiber.await winner\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string result)",
    );
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["10\n"]);
}

#[test]
fn test_multiworker_wait_any() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             val fast = BuiltinFiber.spawn (fn () => 20)\n\
             val slow = BuiltinFiber.spawn (fn () => let val _ = BuiltinTime.sleep 999999 in 10 end)\n\
             val winner = BuiltinFiber.wait_any [fast, slow]\n\
             val result = BuiltinFiber.await winner\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string result)",
    );
    let runtime =
        ThreadedRuntime::new(4).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["20\n"]);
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
fn test_multiworker_concurrent_sleep() {
    // Multiple children sleeping concurrently with multiple workers
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val a = BuiltinFiber.spawn (fn () => BuiltinTime.sleep 999999)\n\
             val b = BuiltinFiber.spawn (fn () => BuiltinTime.sleep 999999)\n\
             val c = BuiltinFiber.spawn (fn () => BuiltinTime.sleep 999999)\n\
             val _ = BuiltinFiber.await a\n\
             val _ = BuiltinFiber.await b\n\
             val _ = BuiltinFiber.await c\n\
             val _ = BuiltinStdio.println \"all done\"",
    );
    let runtime =
        ThreadedRuntime::new(4).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["all done\n"]);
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
        .processes
        .get(&pid)
        .map(|process| format!("{:?}", process.status))
        .unwrap_or_else(|| "<missing>".into());
    assert_eq!(status, "Done");
    let remaining = runtime.table.processes.len();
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
fn test_multiworker_stress_spawn_await_loop() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             fun loop n =\n\
               if n = 0 then ()\n\
               else\n\
                 let\n\
                   val child = BuiltinFiber.spawn (fn () => n)\n\
                   val _ = BuiltinFiber.await child\n\
                 in\n\
                   loop (n - 1)\n\
                 end\n\
             val _ = loop 100\n\
             val _ = BuiltinStdio.println \"done\"",
    );
    let runtime = ThreadedRuntime::new(4);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["done\n"]);
}

// --- Scope cleanup tests ---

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
    assert_eq!(runtime.table.processes.len(), 1);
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
    assert_eq!(runtime.table.processes.len(), 1);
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
    assert_eq!(runtime.table.processes.len(), 1);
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
    assert_eq!(runtime.table.processes.len(), 1);
}

/// `count` children each evaluating `child`, awaited with
/// `await_process_result` so that a failed child does not fail the root
/// by itself. The root prints how many children succeeded.
fn spawn_children_program(count: usize, child: &str) -> CompiledProgram {
    let mut source = String::from(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             import __Builtin.String\n",
    );
    source.push_str(&format!(
            "fun spawn_all n acc = if n = 0 then acc else spawn_all (n - 1) (BuiltinFiber.spawn (fn () => {child}) :: acc)\n\
             fun join_all ps ok = case ps of [] => ok | p :: rest => (case BuiltinFiber.await_result p of BuiltinFiber.Ok _ => join_all rest (ok + 1) | BuiltinFiber.Err _ => join_all rest ok)\n\
             val ok = join_all (spawn_all {count} []) 0\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string ok)\n"
        ));
    crate::test_support::compile_source_hermetic(&source)
}

fn tree_budget_vm(program: CompiledProgram) -> crate::builder::VMBuilder {
    crate::builder::VMBuilder::new(program)
        .with_core()
        .register_builtin_name("spawn")
        .register_builtin_name("await_process_result")
}

#[test]
fn test_children_share_the_tree_fuel_budget() {
    const FUEL: u64 = 200_000;
    let program = spawn_children_program(100, "let fun spin () = spin () in spin () end");
    let vm = tree_budget_vm(program).max_fuel(FUEL).build();
    let budget = vm.fuel_budget().unwrap().clone();
    let runtime = ThreadedRuntime::new(4);
    let pid = runtime.spawn_root_vm(vm);
    runtime.run_to_completion().unwrap();

    assert_eq!(runtime.failure(pid), Some(ProcessFailure::FuelExhausted));
    assert_eq!(budget.used(), FUEL, "the tree spent exactly its budget");
    assert_eq!(runtime.table.processes.len(), 1);
}

#[test]
fn test_children_share_the_tree_io_budget() {
    const IO_BYTES: u64 = 1_000;
    let program = spawn_children_program(
        100,
        "let fun spam () = let val _ = BuiltinStdio.print \"0123456789\" in spam () end in spam () end",
    );
    let vm = tree_budget_vm(program).max_io_bytes(IO_BYTES).build();
    let budget = vm.heap().io_budget().unwrap().clone();
    let runtime = ThreadedRuntime::new(4);
    let pid = runtime.spawn_root_vm(vm);
    runtime.run_to_completion().unwrap();

    // 100 ten-byte prints fill the budget exactly; every child then
    // fails, and so does the root's final println.
    assert_eq!(budget.used(), IO_BYTES);
    let failure = format!("{:?}", runtime.failure(pid));
    assert!(failure.contains("io limit exceeded"), "{failure}");
    assert!(runtime.table.get_output(pid).is_empty());
}

#[test]
fn test_children_share_the_tree_host_work_budget() {
    const HOST_WORK: u64 = 5_000;
    let program = spawn_children_program(
        100,
        "let fun measure n = measure (n + BuiltinString.length \"abc\") in measure 0 end",
    );
    let vm = tree_budget_vm(program).max_host_work(HOST_WORK).build();
    let budget = vm.heap().host_work_budget().unwrap().clone();
    let runtime = ThreadedRuntime::new(4);
    let pid = runtime.spawn_root_vm(vm);
    runtime.run_to_completion().unwrap();

    // Children charge host work until the budget cannot cover the next
    // call, then fail. Receiving a failed join result costs no host
    // work, so the root finishes and reports that no child succeeded.
    let used = budget.used();
    assert!(used <= HOST_WORK && used > HOST_WORK - 100, "used {used}");
    assert!(runtime.failure(pid).is_none(), "{:?}", runtime.failure(pid));
    assert_eq!(runtime.table.get_output(pid), vec!["0\n"]);
}

#[test]
fn test_unused_child_budget_stays_with_the_tree() {
    // The child uses a little fuel and returns; the parent can then spend
    // everything the child did not use.
    const FUEL: u64 = 100_000;
    let program = compile(
        "import __Builtin.Fiber\n\
             fun count n = if n = 0 then 0 else count (n - 1)\n\
             val c = BuiltinFiber.spawn (fn () => count 100)\n\
             val _ = BuiltinFiber.await_result c\n\
             fun spin () = spin ()\n\
             val _ = spin ()\n",
    );
    let vm = tree_budget_vm(program).max_fuel(FUEL).build();
    let budget = vm.fuel_budget().unwrap().clone();
    let runtime = ThreadedRuntime::new(2);
    let pid = runtime.spawn_root_vm(vm);
    runtime.run_to_completion().unwrap();

    assert_eq!(runtime.failure(pid), Some(ProcessFailure::FuelExhausted));
    assert_eq!(budget.used(), FUEL, "nothing is lost or counted twice");
}

#[test]
fn test_spawn_capturing_exponential_dag_fails_fast() {
    // `grow 30` is 31 heap objects that expand into 2^31 nodes when
    // copied. (The plan's `val x1 = (x0, x0) ... val x30` version gives a
    // tuple type with 2^30 leaves, which the type checker cannot handle.)
    let program = compile(
        "import __Builtin.Fiber\n\
             datatype T = Leaf | Node of T * T\n\
             fun grow n acc = if n = 0 then acc else grow (n - 1) (Node (acc, acc))\n\
             val c = let val x30 = grow 30 Leaf in BuiltinFiber.spawn (fn () => case x30 of Leaf => 0 | Node _ => 1) end\n\
             val _ = BuiltinFiber.await_result c\n",
    );
    let vm = tree_budget_vm(program).build();
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root_vm(vm);
    let started = std::time::Instant::now();
    runtime.run_to_completion().unwrap();
    let elapsed = started.elapsed();

    let failure = format!("{:?}", runtime.failure(pid));
    assert!(failure.contains("max_message_bytes"), "{failure}");
    eprintln!("x30 capture failed after {elapsed:?}");
    assert!(
        elapsed < std::time::Duration::from_millis(100),
        "took {elapsed:?}"
    );
}

#[test]
fn test_spawn_limits_are_enforced() {
    // Ten children that never finish: the fourth spawn exceeds
    // max_live_processes = 3 and fails the root.
    let program = compile(
        "import __Builtin.Fiber\n\
             fun spawn_all n = if n = 0 then () else let val _ = BuiltinFiber.spawn (fn () => let fun spin () = spin () in spin () end) in spawn_all (n - 1) end\n\
             val _ = spawn_all 10\n",
    );
    let vm = tree_budget_vm(program).max_live_processes(3).build();
    let runtime = ThreadedRuntime::new(2);
    let pid = runtime.spawn_root_vm(vm);
    runtime.run_to_completion().unwrap();
    let failure = format!("{:?}", runtime.failure(pid));
    assert!(failure.contains("max_live_processes (3)"), "{failure}");
    assert_eq!(runtime.table.processes.len(), 1, "children are cancelled");

    // Children that finish free their slot, but max_spawns counts every
    // spawn.
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             fun spawn_all n = if n = 0 then () else let val c = BuiltinFiber.spawn (fn () => 0) val _ = BuiltinFiber.await_result c in spawn_all (n - 1) end\n\
             val _ = spawn_all 10\n\
             val _ = BuiltinStdio.println \"done\"\n",
    );
    let vm = tree_budget_vm(program.clone())
        .max_live_processes(1)
        .build();
    let runtime = ThreadedRuntime::new(2);
    let pid = runtime.spawn_root_vm(vm);
    runtime.run_to_completion().unwrap();
    assert!(runtime.failure(pid).is_none(), "{:?}", runtime.failure(pid));

    let vm = tree_budget_vm(program).max_spawns(5).build();
    let runtime = ThreadedRuntime::new(2);
    let pid = runtime.spawn_root_vm(vm);
    runtime.run_to_completion().unwrap();
    let failure = format!("{:?}", runtime.failure(pid));
    assert!(failure.contains("max_spawns (5)"), "{failure}");
}

// --- read_text outcomes (#280 section 1) -------------------------------------

/// Where a builtin runs: inline in the VM, or as an async I/O request.
#[derive(Clone, Copy, Debug)]
enum ReadPath {
    Direct,
    Async,
}

#[derive(Debug)]
struct ReadRun {
    output: Vec<String>,
    failure: Option<String>,
    io_bytes: u64,
}

/// `show path` prints the outcome of `Filesystem.read_text path`.
const SHOW_READ: &str = "import Std.Filesystem\n\
    import Std.Int\n\
    import Std.Result\n\
    import Std.Stdio\n\
    fun show path =\n\
      Stdio.println (\n\
        case Filesystem.run (fn () => Filesystem.read_text path) of\n\
            Result.Ok text => \"Ok \" ^ text\n\
          | Result.Err (Filesystem.Io Filesystem.NotFound) => \"Err NotFound\"\n\
          | Result.Err (Filesystem.Io Filesystem.PermissionDenied) => \"Err PermissionDenied\"\n\
          | Result.Err (Filesystem.InvalidUtf8 offset) => \"Err InvalidUtf8 \" ^ Int.to_string offset\n\
          | Result.Err _ => \"unexpected failure\")\n";

/// Run `body` after [`SHOW_READ`] on one path, optionally under a
/// filesystem root and an I/O budget.
fn run_read(path: ReadPath, body: &str, root: Option<&Path>, max_io_bytes: Option<u64>) -> ReadRun {
    let program = crate::test_support::compile_source_hermetic(&format!("{SHOW_READ}{body}"));
    let mut vm = VM::new(program);
    vm.enable_output_capture();
    if let Some(root) = root {
        vm.set_fs_root(root.to_string_lossy().to_string());
    }
    if let Some(max) = max_io_bytes {
        vm.set_max_io_bytes(max);
    }
    run_read_vm(path, vm)
}

fn run_read_vm(path: ReadPath, mut vm: VM) -> ReadRun {
    match path {
        ReadPath::Direct => {
            let failure = vm.run().err().map(|e| e.message);
            ReadRun {
                output: vm.get_output().to_vec(),
                failure,
                io_bytes: vm.io_bytes_used(),
            }
        }
        ReadPath::Async => {
            let runtime = ThreadedRuntime::new(1);
            let pid = runtime.spawn_root_vm(vm);
            runtime.run_to_completion().unwrap();
            let io_bytes = runtime
                .table
                .processes
                .get(&pid)
                .expect("root process")
                .vm
                .io_bytes_used();
            ReadRun {
                output: runtime.table.get_output(pid),
                failure: runtime.failure(pid).map(|failure| failure.to_string()),
                io_bytes,
            }
        }
    }
}

/// Both paths, which must agree. The byte counts are compared only for a
/// run that does not stop: the async path also charges a stop message.
fn run_read_both(body: &str, root: Option<&Path>, max_io_bytes: Option<u64>) -> ReadRun {
    let direct = run_read(ReadPath::Direct, body, root, max_io_bytes);
    let threaded = run_read(ReadPath::Async, body, root, max_io_bytes);
    let comparable = |run: &ReadRun| {
        (
            run.output.clone(),
            run.failure.is_some(),
            run.failure.is_none().then_some(run.io_bytes),
        )
    };
    assert_eq!(
        comparable(&direct),
        comparable(&threaded),
        "direct {direct:?}\nasync {threaded:?}"
    );
    direct
}

/// Bytes read plus bytes printed: output counts against the I/O budget too.
fn read_and_printed(read: u64, output: &[String]) -> u64 {
    read + output.iter().map(|line| line.len() as u64).sum::<u64>()
}

/// A directory with `ok.txt` ("hello") and `bad.txt` (invalid UTF-8 at 2).
fn read_fixture(name: &str) -> PathBuf {
    let root = temp_path(name);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("ok.txt"), "hello").unwrap();
    std::fs::write(root.join("bad.txt"), b"ab\xffcd").unwrap();
    root
}

#[test]
fn read_text_outcomes_agree_on_both_paths_with_and_without_a_root() {
    let root = read_fixture("read-outcomes");
    let expected = vec![
        "Ok hello\n".to_string(),
        "Err NotFound\n".to_string(),
        "Err InvalidUtf8 2\n".to_string(),
    ];
    // No policy: absolute paths go straight to the OS.
    let p = |name: &str| root.join(name).to_string_lossy().to_string();
    let body = format!(
        "val _ = show {:?}\nval _ = show {:?}\nval _ = show {:?}\n",
        p("ok.txt"),
        p("missing.txt"),
        p("bad.txt")
    );
    let run = run_read_both(&body, None, None);
    let io_bytes = read_and_printed(10, &expected);
    assert_eq!(
        (run.output, run.failure, run.io_bytes),
        (expected.clone(), None, io_bytes)
    );
    // Under a root: relative paths beneath it.
    let body = "val _ = show \"ok.txt\"\nval _ = show \"missing.txt\"\nval _ = show \"bad.txt\"\n";
    let run = run_read_both(body, Some(&root), None);
    // The invalid file's 5 bytes are charged even though the script gets Err.
    assert_eq!(
        (run.output, run.failure, run.io_bytes),
        (expected, None, io_bytes)
    );
    let _ = std::fs::remove_dir_all(root);
}

/// The same malformed file, admitted and over budget, on both paths: the
/// result and the charge.
#[test]
fn invalid_utf8_is_charged_on_both_paths() {
    let root = read_fixture("read-charge");
    let body = "val _ = show \"bad.txt\"\n";
    let printed = "Err InvalidUtf8 2\n";
    // Admitted: exactly enough budget for the 5 bytes read and the line printed.
    let budget = 5 + printed.len() as u64;
    let run = run_read_both(body, Some(&root), Some(budget));
    assert_eq!(
        (run.output, run.failure, run.io_bytes),
        (vec![printed.to_string()], None, budget)
    );
    // Over budget: the budget caps the read itself, so no outcome is built,
    // and the charge stays in budget. The async path also charges the stop
    // message, which can be what trips.
    for path in [ReadPath::Direct, ReadPath::Async] {
        let run = run_read(path, body, Some(&root), Some(4));
        assert!(run.output.is_empty(), "{path:?}: {run:?}");
        assert!(run.io_bytes <= 4, "{path:?}: {run:?}");
        let failure = run.failure.unwrap_or_default();
        assert!(
            failure.contains("max_io_bytes") || failure.contains("io limit exceeded"),
            "{path:?}: {failure}"
        );
    }
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(all(unix, feature = "builtin-filesystem"))]
#[test]
fn read_text_honors_preopen_failures_in_folder_order() {
    let root = read_fixture("read-preopen");
    let refused = root.join("loop");
    std::os::unix::fs::symlink("loop", &refused).unwrap();
    let empty = root.join("empty");
    std::fs::create_dir(&empty).unwrap();
    let program = crate::test_support::compile_source_hermetic(&format!(
        "{SHOW_READ}val _ = show \"ok.txt\"\n"
    ));
    for path in [ReadPath::Direct, ReadPath::Async] {
        let run = |folders: &[&Path]| {
            let mut vm = VM::new(program.clone());
            vm.enable_output_capture();
            let folders = folders
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            vm.set_fs_builtin_folders([("read_file".into(), folders)].into());
            run_read_vm(path, vm)
        };
        for result in [run(&[&refused, &root]), run(&[&empty, &refused, &root])] {
            assert!(
                result
                    .failure
                    .as_deref()
                    .is_some_and(|e| e.contains("preopen")),
                "{path:?}: {result:?}"
            );
            assert!(result.output.is_empty());
        }
        // Proven misses can advance; a later refusal cannot mask a success.
        let result = run(&[&root.join("missing"), &empty, &root, &refused]);
        assert!(result.failure.is_none(), "{path:?}: {result:?}");
        assert_eq!(result.output, ["Ok hello\n"]);
    }
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn sandbox_denials_stop_the_script_on_both_paths() {
    let root = read_fixture("read-sandbox");
    let outside = temp_path("read-sandbox-outside.txt");
    std::fs::write(&outside, "secret").unwrap();
    std::os::unix::fs::symlink(&outside, root.join("escape.txt")).unwrap();
    for body in [
        // Outside the root: refused before any I/O.
        format!("val _ = show {:?}\n", outside.to_string_lossy()),
        // Inside the root, but a symlink leads out: refused by cap-std.
        "val _ = show \"escape.txt\"\n".to_string(),
    ] {
        for path in [ReadPath::Direct, ReadPath::Async] {
            let run = run_read(path, &body, Some(&root), None);
            assert!(run.output.is_empty(), "{path:?} {body}: {run:?}");
            assert!(run.failure.is_some(), "{path:?} {body}: {run:?}");
        }
    }
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_file(outside);
}

#[cfg(unix)]
#[test]
fn an_os_refusal_is_data_only_without_a_sandbox() {
    use std::os::unix::fs::PermissionsExt;
    let root = read_fixture("read-refused");
    let locked = root.join("locked.txt");
    std::fs::write(&locked, "private").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&locked).is_ok() {
        // Running as a superuser: the OS does not refuse.
        let _ = std::fs::remove_dir_all(root);
        return;
    }
    let run = run_read_both(
        &format!("val _ = show {:?}\n", locked.to_string_lossy()),
        None,
        None,
    );
    assert_eq!(run.output, vec!["Err PermissionDenied\n".to_string()]);
    // Under a policy the same refusal may come from the sandbox: it stops.
    let run = run_read_both("val _ = show \"locked.txt\"\n", Some(&root), None);
    assert!(run.output.is_empty() && run.failure.is_some(), "{run:?}");
    let _ = std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o600));
    let _ = std::fs::remove_dir_all(root);
}
