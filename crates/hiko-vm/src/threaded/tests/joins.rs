use std::sync::Arc;

use super::{compile, compile_file, test_program_path, with_ctx};
use crate::process::{
    AwaitKind, BlockReason, ChildOutcome, ChildRecord, Pid, Process, ProcessFailure, ProcessStatus,
};
use crate::runtime_ops::ChildState;
use crate::threaded::joins::{advance_group, notify_group, wake_any_waiters, wake_join_waiters};
use crate::threaded::lifecycle::park;
use crate::threaded::{ProcessTable, ThreadedRuntime};
use crate::value::Value;
use crate::vm::VM;

fn ready_unit_child(parent: Pid) -> ChildRecord {
    ChildRecord {
        parent,
        outcome: ChildOutcome::Ok(crate::sendable::SendableValue::Unit),
    }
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
        table.live().insert(parent.pid); // owned/in flight, not parked yet
        for &child in &inbox.members {
            table
                .tombstones()
                .insert(child, ready_unit_child(parent.pid));
            table.group_waiters().insert(child, inbox.clone());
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
            let parent = table.processes().get(&Pid(10)).unwrap();
            assert!(parent.is_runnable());
            assert!(parent.join_group.is_none());
            assert!(parent.children.is_empty());
            drop(parent);
            assert_eq!(cx.scheduler.try_dequeue(), Some(Pid(10)));
            advance_group(cx, inbox.clone(), terminations); // stale generation/inbox wake
            assert_eq!(cx.scheduler.try_dequeue(), None);
        });
        assert!(table.group_waiters().is_empty());
        assert!(table.tombstones().is_empty());
        assert_eq!(budget.used(), 0);
    }
}

#[test]
fn bulk_group_cancellation_between_registration_and_park_releases_everything() {
    let table = ProcessTable::new();
    let (parent, inbox, budget) = group_parent();
    table.live().insert(parent.pid);
    table.pending_cancels().insert(parent.pid);
    for &child in &inbox.members {
        table
            .tombstones()
            .insert(child, ready_unit_child(parent.pid));
        table.group_waiters().insert(child, inbox.clone());
    }
    with_ctx(&table, |cx, terminations| {
        park(cx, parent, terminations);
    });
    with_ctx(&table, |cx, terminations| {
        advance_group(cx, inbox, terminations);
    });
    assert!(matches!(
        table.processes().get(&Pid(10)).unwrap().status,
        ProcessStatus::Failed(ProcessFailure::Cancelled)
    ));
    assert!(table.group_waiters().is_empty());
    assert!(table.tombstones().is_empty());
    assert!(table.live().is_empty());
    assert_eq!(budget.used(), 0);
}

#[test]
fn test_threaded_invariants_reject_stale_wait_any_registration() {
    let runtime = ThreadedRuntime::new(1);
    let waiter = runtime.spawn_root(compile("val _ = ()"));
    let child = Pid(999);
    runtime.table.any_waiters().insert(child, vec![waiter]);

    let err = runtime.check_invariants().unwrap_err();
    assert!(err.contains("any_waiters contains unknown child"));
}

#[test]
fn test_wake_any_waiters_removes_missing_waiter_registrations() {
    let table = ProcessTable::new();
    let waiter = Pid(10);
    let child1 = Pid(11);
    let child2 = Pid(12);
    table.any_waiters().insert(child1, vec![waiter]);
    table.any_waiters().insert(child2, vec![waiter]);

    with_ctx(&table, |cx, t| wake_any_waiters(cx, child1, t));

    assert!(!table.any_waiters().contains_key(&child1));
    assert!(
        !table
            .any_waiters()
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
    table.any_waiters().insert(child1, vec![waiter]);
    table.any_waiters().insert(child2, vec![waiter]);

    with_ctx(&table, |cx, t| wake_any_waiters(cx, child1, t));

    assert!(!table.any_waiters().contains_key(&child1));
    // The waiter is live, so it may register for other children at any
    // moment; only the entry for the finished child is removed.
    assert!(
        table
            .any_waiters()
            .get(&child2)
            .is_some_and(|waiters| waiters.contains(&waiter))
    );
}

#[test]
fn test_wake_join_waiters_removes_missing_waiter_registrations() {
    let table = ProcessTable::new();
    let waiter = Pid(10);
    let child1 = Pid(11);
    let child2 = Pid(12);
    table.waiters().insert(child1, vec![waiter]);
    table.waiters().insert(child2, vec![waiter]);
    table.tombstones().insert(child1, ready_unit_child(waiter));

    with_ctx(&table, |cx, t| wake_join_waiters(cx, child1, t));

    assert!(!table.waiters().contains_key(&child1));
    assert!(
        !table
            .waiters()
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
    table.live().insert(current_child);
    table.waiters().insert(old_child, vec![waiter]);
    table.waiters().insert(current_child, vec![waiter]);
    table
        .tombstones()
        .insert(old_child, ready_unit_child(waiter));

    with_ctx(&table, |cx, t| wake_join_waiters(cx, old_child, t));

    assert!(!table.waiters().contains_key(&old_child));
    assert_eq!(
        table.waiters().get(&current_child).map(|w| w.clone()),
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
    table.live().insert(current_child);
    table.any_waiters().insert(old_child, vec![waiter]);
    table.any_waiters().insert(current_child, vec![waiter]);

    with_ctx(&table, |cx, t| wake_any_waiters(cx, old_child, t));

    assert!(!table.any_waiters().contains_key(&old_child));
    assert_eq!(
        table.any_waiters().get(&current_child).map(|w| w.clone()),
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
    table.waiters().insert(child1, vec![waiter]);
    table.waiters().insert(child2, vec![waiter]);
    table.tombstones().insert(child1, ready_unit_child(waiter));

    with_ctx(&table, |cx, t| wake_join_waiters(cx, child1, t));

    assert!(!table.waiters().contains_key(&child1));
    // The waiter is live, so it may register for other children at any
    // moment; only the entry for the finished child is removed.
    assert!(
        table
            .waiters()
            .get(&child2)
            .is_some_and(|waiters| waiters.contains(&waiter))
    );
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
                .processes()
                .iter()
                .any(|p| matches!(p.status, ProcessStatus::Failed(_)))
    );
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

    assert_eq!(runtime.table.processes().len(), 1);
    assert!(runtime.table.processes().contains_key(&pid));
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

    assert_eq!(runtime.table.processes().len(), 1);
    let status = runtime
        .table
        .processes()
        .get(&pid)
        .map(|p| format!("{:?}", p.status))
        .expect("root process should exist");
    assert!(status.contains("Failed"));
}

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
