//! Park, resume, terminate, and cancel owned processes.

use super::Ctx;
use super::joins::{
    notify_group, remove_any_waiter_registration, remove_waiter, wake_any_waiters,
    wake_join_waiters,
};
use crate::process::{
    BlockReason, ChildOutcome, ChildRecord, Pid, Process, ProcessFailure, ProcessStatus,
};
use crate::runtime_ops::ChildState;
#[cfg(test)]
use crate::sync::atomic::Ordering;
use crate::value::Value;

/// Processes waiting to be terminated. Transitions push here instead of
/// recursing, so cascades (a failure propagating up an await chain, a
/// cancellation propagating down a process tree) run in constant stack.
pub(super) type Terminations = Vec<(Process, ChildOutcome)>;

pub(super) fn fail_deadlocked(cx: Ctx<'_>, stuck: &[Pid]) {
    let mut terminations = Terminations::new();
    for &pid in stuck {
        let Some(process) = cx.table.take_blocked(pid, |reason| {
            matches!(
                reason,
                BlockReason::Await { .. } | BlockReason::WaitAny(_) | BlockReason::JoinGroup(_)
            )
        }) else {
            continue;
        };
        clear_blocked_registration(cx, &process);
        terminations.push((
            process,
            ChildOutcome::Err(ProcessFailure::runtime(
                "deadlock: process blocked with no possible waker",
            )),
        ));
    }
    drain_terminations(cx, &mut terminations);
}

/// Return an owned, runnable process to the table and queue it.
pub(super) fn resume(cx: Ctx<'_>, mut process: Process) {
    let pid = process.pid;
    process.status = ProcessStatus::Runnable;
    cx.table.processes.insert(pid, process);
    cx.scheduler.enqueue(pid);
}

/// Return an owned, blocked process to the table. Its block registration must
/// already be in place. Observes a cancellation requested while it was owned.
pub(super) fn park(cx: Ctx<'_>, process: Process, terminations: &mut Terminations) {
    debug_assert!(matches!(process.status, ProcessStatus::Blocked(_)));
    let pid = process.pid;
    cx.table.processes.insert(pid, process);
    if cx.table.pending_cancels.remove(&pid).is_some() {
        try_cancel_in_table(cx, pid, terminations);
    }
}

/// Terminate an owned process. The single entry point for terminal
/// transitions; see [`finish_process`].
pub(super) fn terminate_process(cx: Ctx<'_>, process: Process, outcome: ChildOutcome) {
    let mut terminations = vec![(process, outcome)];
    drain_terminations(cx, &mut terminations);
}

pub(super) fn drain_terminations(cx: Ctx<'_>, terminations: &mut Terminations) {
    while let Some((process, outcome)) = terminations.pop() {
        finish_process(cx, process, outcome, terminations);
    }
}

/// Make an owned process terminal:
///
/// 1. record the outcome: a tombstone for a child whose parent is alive,
///    nothing for a child whose parent is gone, a terminal status for a root;
/// 2. stop being live;
/// 3. cancel live children and reap the tombstones of terminated ones;
/// 4. wake processes blocked on this one.
///
/// Step 1 precedes step 2 so that "not live" always implies "terminal outcome
/// recorded or reaped". A child and its parent terminating concurrently each
/// record their own state before reading the other's, so either the child sees
/// the parent gone and reaps itself, or the parent sees the child's tombstone
/// and reaps it.
fn finish_process(
    cx: Ctx<'_>,
    mut process: Process,
    outcome: ChildOutcome,
    terminations: &mut Terminations,
) {
    let pid = process.pid;
    let children = std::mem::take(&mut process.children);
    if let Some(group) = process.join_group.take() {
        for child in group.pending_pids() {
            cx.table.group_waiters.remove(&child);
        }
    }
    cx.scheduler.remove(pid);

    match process.parent {
        Some(parent) => {
            // Free the VM, heap and stack before publishing the tombstone.
            drop(process);
            cx.table
                .tombstones
                .insert(pid, ChildRecord { parent, outcome });
            #[cfg(test)]
            cx.table
                .max_tombstones
                .fetch_max(cx.table.tombstones.len(), Ordering::SeqCst);
            if !cx.table.live.contains(&parent) {
                cx.table.tombstones.remove(&pid);
            }
        }
        None => {
            process.status = match outcome {
                ChildOutcome::Ok(_) => ProcessStatus::Done,
                ChildOutcome::Err(failure) => ProcessStatus::Failed(failure),
            };
            cx.table.processes.insert(pid, process);
        }
    }

    cx.table.live.remove(&pid);
    cx.table.pending_cancels.remove(&pid);

    // Scope exit: children must not outlive their parent. A child that is
    // terminating concurrently may already have its tombstone even though it
    // is still live, so always remove the tombstone after cancelling; a child
    // that records its tombstone later sees this process gone and reaps it.
    for child in children {
        if cx.table.live.contains(&child) {
            cancel_pid(cx, child, terminations);
        }
        cx.table.tombstones.remove(&child);
    }

    notify_group(cx, pid, terminations);
    wake_any_waiters(cx, pid, terminations);
    wake_join_waiters(cx, pid, terminations);
}

/// Cancel a live process wherever it currently is.
pub(super) fn cancel_pid(cx: Ctx<'_>, pid: Pid, terminations: &mut Terminations) {
    if try_cancel_in_table(cx, pid, terminations) {
        return;
    }
    // Out of the table: leave a request for its owner.
    cx.table.pending_cancels.insert(pid);
    if !cx.table.live.contains(&pid) {
        // It terminated meanwhile; don't leave a stale request behind.
        cx.table.pending_cancels.remove(&pid);
        return;
    }
    // The owner may have parked it before seeing the request.
    try_cancel_in_table(cx, pid, terminations);
}

/// Cancel `pid` if it is in the table. Returns false if it is not.
fn try_cancel_in_table(cx: Ctx<'_>, pid: Pid, terminations: &mut Terminations) -> bool {
    loop {
        if let Some(process) = cx.table.take_blocked(pid, |_| true) {
            // Cancelling a blocked process wakes it right away: it stops
            // waiting (timers and I/O are cancelled) and terminates now.
            clear_blocked_registration(cx, &process);
            terminations.push((process, ChildOutcome::Err(ProcessFailure::Cancelled)));
            return true;
        }
        let Some(mut process) = cx.table.processes.get_mut(&pid) else {
            return false;
        };
        match process.status {
            // Observed by the VM at the start of its next slice.
            ProcessStatus::Runnable => process.vm.request_cancellation(),
            // Parked between our two lookups; take it.
            ProcessStatus::Blocked(_) => continue,
            // A terminated root: nothing to cancel.
            ProcessStatus::Done | ProcessStatus::Failed(_) => {}
        }
        return true;
    }
}

/// Remove the registration that makes `process` (blocked, owned) wakeable.
fn clear_blocked_registration(cx: Ctx<'_>, process: &Process) {
    let pid = process.pid;
    let ProcessStatus::Blocked(reason) = &process.status else {
        return;
    };
    match reason {
        BlockReason::Await { child, .. } => remove_waiter(&cx.table.waiters, *child, pid),
        BlockReason::WaitAny(child_pids) => {
            remove_any_waiter_registration(cx.table, pid, child_pids)
        }
        BlockReason::JoinGroup(_) => {
            if let Some(group) = &process.join_group {
                for child in group.pending_pids() {
                    cx.table.group_waiters.remove(&child);
                }
            }
        }
        BlockReason::Io(token) => {
            cx.table.io_waiters.remove(token);
            cx.io.cancel(*token);
        }
    }
}

pub(super) fn handle_cancel(cx: Ctx<'_>, mut parent: Process, child_pid: Pid) {
    let parent_pid = parent.pid;
    let mut terminations = Terminations::new();

    let failure = match cx.table.classify_child(&parent, child_pid) {
        ChildState::Live => {
            cancel_pid(cx, child_pid, &mut terminations);
            None
        }
        // Cancelling a finished child is a no-op.
        ChildState::Terminated | ChildState::Reaped => None,
        ChildState::NotChild => Some(format!(
            "cancel: process {child_pid:?} is not a child of {parent_pid:?}"
        )),
        ChildState::Unknown => Some(format!("cancel: unknown process {child_pid:?}")),
    };

    // Finish the cancelled child before the parent can observe it.
    drain_terminations(cx, &mut terminations);

    match failure {
        None => {
            parent.vm.stack.pop();
            parent.vm.push_value(Value::Unit);
            resume(cx, parent);
        }
        Some(message) => {
            terminate_process(
                cx,
                parent,
                ChildOutcome::Err(ProcessFailure::runtime(message)),
            );
        }
    }
}
