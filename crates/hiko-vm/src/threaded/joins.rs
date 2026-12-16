//! Child join registration and wakeups. Register, park, then recheck.

use std::sync::Arc;

use super::Ctx;
use super::lifecycle::{
    Terminations, cancel_pid, drain_terminations, park, resume, terminate_process,
};
use super::process_table::NotTaken;
use crate::process::{
    AwaitKind, BlockReason, ChildOutcome, Pid, Process, ProcessFailure, ProcessStatus,
};
use crate::runtime_ops::{ChildState, dedup_pids, deliver_await_outcome};

pub(super) fn handle_await(
    cx: Ctx<'_>,
    mut parent: Process,
    child_pid: Pid,
    await_kind: AwaitKind,
) {
    let parent_pid = parent.pid;
    let mut terminations = Terminations::new();

    match cx.table.classify_child(&parent, child_pid) {
        ChildState::Live => {
            block_on_child(cx, parent, child_pid, await_kind, &mut terminations);
        }
        ChildState::Terminated => match cx.table.take_tombstone(child_pid) {
            Some(record) => {
                consume_child(
                    cx,
                    parent,
                    child_pid,
                    record.outcome,
                    await_kind,
                    &mut terminations,
                );
            }
            None => {
                // Unreachable while the parent is alive; report it as joined.
                parent.children.remove(&child_pid);
                deliver_already_joined(cx, parent, await_kind, &mut terminations);
            }
        },
        ChildState::Reaped => {
            deliver_already_joined(cx, parent, await_kind, &mut terminations);
        }
        ChildState::NotChild => terminations.push((
            parent,
            ChildOutcome::Err(ProcessFailure::runtime(format!(
                "await: process {child_pid:?} is not a child of {parent_pid:?}"
            ))),
        )),
        ChildState::Unknown => terminations.push((
            parent,
            ChildOutcome::Err(ProcessFailure::runtime(format!(
                "await: unknown process {child_pid:?}"
            ))),
        )),
    }

    drain_terminations(cx, &mut terminations);
}

/// Deliver a terminated child's outcome to its owned parent, consuming it.
fn consume_child(
    cx: Ctx<'_>,
    mut parent: Process,
    child_pid: Pid,
    outcome: ChildOutcome,
    await_kind: AwaitKind,
    terminations: &mut Terminations,
) {
    parent.children.remove(&child_pid);
    match deliver_await_outcome(&mut parent.vm, await_kind, outcome) {
        Ok(()) => resume(cx, parent),
        Err(failure) => terminations.push((parent, ChildOutcome::Err(failure))),
    }
}

/// The child's result was already consumed (or the pid is no longer known).
fn deliver_already_joined(
    cx: Ctx<'_>,
    mut parent: Process,
    await_kind: AwaitKind,
    terminations: &mut Terminations,
) {
    match crate::runtime_ops::deliver_already_joined(&mut parent.vm, await_kind) {
        Ok(()) => resume(cx, parent),
        Err(failure) => terminations.push((parent, ChildOutcome::Err(failure))),
    }
}

/// Block an owned parent on a live child. See the module docs for the wake
/// protocol: register, park, then recheck.
fn block_on_child(
    cx: Ctx<'_>,
    mut parent: Process,
    child_pid: Pid,
    await_kind: AwaitKind,
    terminations: &mut Terminations,
) {
    let parent_pid = parent.pid;
    parent.status = ProcessStatus::Blocked(BlockReason::Await {
        child: child_pid,
        kind: await_kind,
    });
    cx.table.add_join_waiter(child_pid, parent_pid);
    park(cx, parent, terminations);

    if !cx.table.is_live(child_pid) {
        wake_join_waiters(cx, child_pid, terminations);
    }
}

pub(super) fn handle_await_all(
    cx: Ctx<'_>,
    mut parent: Process,
    admission: crate::runtime_ops::GroupAdmission,
) {
    let Some(id) = parent.join_generation.checked_add(1) else {
        terminate_process(
            cx,
            parent,
            ChildOutcome::Err(ProcessFailure::runtime(
                "fiber_await_all: group generation exhausted",
            )),
        );
        return;
    };
    parent.join_generation = id;
    let group = crate::runtime_ops::JoinGroup::admit(
        admission,
        parent.pid,
        id,
        parent.vm.heap.max_message_bytes(),
        |pid| cx.table.classify_child(&parent, pid),
    );
    let mut group = match group {
        Ok(group) => group,
        Err(failure) => {
            terminate_process(cx, parent, ChildOutcome::Err(failure));
            return;
        }
    };
    // Admission invalidity wins. Otherwise scan once for the leftmost ready
    // failure, without first charging/retaining successful peers.
    if group.cause.is_none() {
        let failed = group
            .inbox
            .members
            .iter()
            .copied()
            .find(|&pid| !cx.table.is_live(pid) && cx.table.has_failed_tombstone(pid));
        if let Some(pid) = failed
            && let Some(record) = cx.table.take_tombstone(pid)
        {
            parent.children.remove(&pid);
            group.complete(pid, record.outcome, &mut parent.vm.heap);
        }
    }
    let inbox = group.inbox.clone();
    for pid in group.pending_pids() {
        cx.table.add_group_waiter(pid, inbox.clone());
    }
    parent.status = ProcessStatus::Blocked(BlockReason::JoinGroup(id));
    parent.join_group = Some(group);
    let mut terminations = Terminations::new();
    park(cx, parent, &mut terminations);
    // Exactly one full recheck after registration, published as a batch and
    // advanced once below. Concurrent notifications queue while the parent is
    // owned; later parks recheck only the inbox.
    for &pid in &inbox.members {
        if !cx.table.is_live(pid)
            && let Some(waiter) = cx.table.take_group_waiter(pid)
        {
            waiter.publish(pid);
        }
    }
    advance_group(cx, inbox, &mut terminations);
    drain_terminations(cx, &mut terminations);
}

pub(super) fn notify_group(cx: Ctx<'_>, child: Pid, terminations: &mut Terminations) {
    let Some(inbox) = cx.table.take_group_waiter(child) else {
        return;
    };
    inbox.publish(child);
    advance_group(cx, inbox, terminations);
}

pub(super) fn advance_group(
    cx: Ctx<'_>,
    inbox: Arc<crate::runtime_ops::GroupInbox>,
    terminations: &mut Terminations,
) {
    loop {
        let mut parent = match cx.table.take_waiter(
            inbox.parent,
            |reason| matches!(reason, BlockReason::JoinGroup(id) if *id == inbox.id),
        ) {
            Ok(parent) => parent,
            // In-flight notifications remain in the reserved queue. Its owner
            // rechecks after parking, rather than rescanning all member pids.
            Err(_) => return,
        };
        let Some(mut group) = parent.join_group.take() else {
            terminations.push((
                parent,
                ChildOutcome::Err(ProcessFailure::runtime("fiber_await_all: missing group")),
            ));
            return;
        };
        while let Some(child) = inbox.pop() {
            if !group.is_pending(child) {
                continue;
            }
            let outcome = cx
                .table
                .take_tombstone(child)
                .map(|r| r.outcome)
                .unwrap_or_else(|| {
                    ChildOutcome::Err(ProcessFailure::runtime(
                        "fiber_await_all: missing completion",
                    ))
                });
            parent.children.remove(&child);
            group.complete(child, outcome, &mut parent.vm.heap);
        }
        if group.begin_cleanup() {
            for child in group.pending_pids() {
                cancel_pid(cx, child, terminations);
            }
        }
        if group.ready() {
            match group.deliver(&mut parent.vm) {
                Ok(()) => resume(cx, parent),
                Err(failure) => terminations.push((parent, ChildOutcome::Err(failure))),
            }
        } else {
            parent.join_group = Some(group);
            park(cx, parent, terminations);
            if inbox.has_events() {
                continue;
            }
        }
        return;
    }
}

pub(super) fn handle_wait_any(cx: Ctx<'_>, mut parent: Process, child_pids: Vec<Pid>) {
    let parent_pid = parent.pid;
    let child_pids = dedup_pids(child_pids);

    if child_pids.is_empty() {
        terminate_process(
            cx,
            parent,
            ChildOutcome::Err(ProcessFailure::runtime(
                "wait_any: expected non-empty pid list",
            )),
        );
        return;
    }

    for &child_pid in &child_pids {
        let failure = match cx.table.classify_child(&parent, child_pid) {
            ChildState::Live => continue,
            // Already terminal: the leftmost such pid wins immediately.
            ChildState::Terminated | ChildState::Reaped => {
                match crate::runtime_ops::deliver_pid_to_parent(&mut parent.vm, child_pid) {
                    Ok(()) => resume(cx, parent),
                    Err(failure) => terminate_process(cx, parent, ChildOutcome::Err(failure)),
                }
                return;
            }
            ChildState::NotChild => {
                format!("wait_any: process {child_pid:?} is not a child of {parent_pid:?}")
            }
            ChildState::Unknown => format!("wait_any: unknown process {child_pid:?}"),
        };
        terminate_process(
            cx,
            parent,
            ChildOutcome::Err(ProcessFailure::runtime(failure)),
        );
        return;
    }

    // Every listed child is live. Register with each, park, then recheck.
    parent.status = ProcessStatus::Blocked(BlockReason::WaitAny(child_pids.clone()));
    cx.table.add_any_waiter(parent_pid, &child_pids);
    let mut terminations = Terminations::new();
    park(cx, parent, &mut terminations);

    if let Some(&finished) = child_pids
        .iter()
        .find(|&&child_pid| !cx.table.is_live(child_pid))
    {
        wake_any_waiters(cx, finished, &mut terminations);
    }
    drain_terminations(cx, &mut terminations);
}

// --- Waking ----------------------------------------------------------------------

pub(super) fn wake_any_waiters(cx: Ctx<'_>, finished_pid: Pid, terminations: &mut Terminations) {
    let Some(waiter_pids) = cx.table.any_waiters_of(finished_pid) else {
        return;
    };

    for waiter_pid in waiter_pids {
        let mut waiter = match cx.table.take_waiter(waiter_pid, |reason| {
            matches!(reason, BlockReason::WaitAny(child_pids) if child_pids.contains(&finished_pid))
        }) {
            Ok(waiter) => waiter,
            Err(NotTaken::InFlight) => continue,
            Err(NotTaken::Stale) => {
                cx.table.remove_stale_any_waiter(finished_pid, waiter_pid);
                continue;
            }
        };
        let ProcessStatus::Blocked(BlockReason::WaitAny(child_pids)) = &waiter.status else {
            unreachable!("take_waiter returned a process not blocked in wait_any");
        };
        let child_pids = child_pids.clone();

        // The finished pid is only a wakeup signal; the semantic winner is the
        // leftmost terminated pid in the parent's original wait_any list.
        // Every listed pid is a child of the waiter or already reaped, so
        // "not live" means "terminated".
        let Some(winner) = child_pids
            .iter()
            .copied()
            .find(|&child_pid| !cx.table.is_live(child_pid))
        else {
            park(cx, waiter, terminations);
            continue;
        };

        cx.table.remove_any_waiter(waiter_pid, &child_pids);
        match crate::runtime_ops::deliver_pid_to_parent(&mut waiter.vm, winner) {
            Ok(()) => resume(cx, waiter),
            Err(failure) => terminations.push((waiter, ChildOutcome::Err(failure))),
        }
    }
}

pub(super) fn wake_join_waiters(cx: Ctx<'_>, finished_pid: Pid, terminations: &mut Terminations) {
    let Some(waiter_pids) = cx.table.join_waiters_of(finished_pid) else {
        return;
    };

    if !cx.table.has_tombstone(finished_pid) {
        // Reaped: its parent is gone, so nobody can still be waiting.
        cx.table.clear_join_waiters(finished_pid);
        return;
    }

    for waiter_pid in waiter_pids {
        let waiter = match cx.table.take_waiter(
            waiter_pid,
            |reason| matches!(reason, BlockReason::Await { child, .. } if *child == finished_pid),
        ) {
            Ok(waiter) => waiter,
            Err(NotTaken::InFlight) => continue,
            Err(NotTaken::Stale) => {
                cx.table.remove_stale_join_waiter(finished_pid, waiter_pid);
                continue;
            }
        };
        let ProcessStatus::Blocked(BlockReason::Await { kind, .. }) = waiter.status else {
            unreachable!("take_waiter returned a process not blocked in await");
        };
        cx.table.remove_join_waiter(finished_pid, waiter_pid);

        // Only the parent may await a child, so this waiter is the parent and
        // delivery consumes the tombstone.
        match cx.table.take_tombstone(finished_pid) {
            Some(record) => {
                consume_child(cx, waiter, finished_pid, record.outcome, kind, terminations);
            }
            None => {
                let mut waiter = waiter;
                waiter.children.remove(&finished_pid);
                deliver_already_joined(cx, waiter, kind, terminations);
            }
        }
    }
}
