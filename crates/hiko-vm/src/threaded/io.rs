//! I/O waits: registration, completion, and cancellation.

use super::Ctx;
use super::lifecycle::{Terminations, drain_terminations, park, resume, terminate_process};
use crate::io_backend::{IoContext, IoRequest, IoResult, IoToken};
use crate::process::{BlockReason, ChildOutcome, Process, ProcessFailure, ProcessStatus};
use crate::runtime_ops::deliver_result_to_parent;
use crate::sync::atomic::{AtomicU64, Ordering};

/// Block an owned process on `request` and hand it to the backend.
pub(super) fn block_on_io(
    cx: Ctx<'_>,
    mut process: Process,
    request: IoRequest,
    next_io_token: &AtomicU64,
) {
    let pid = process.pid;
    let token = IoToken(next_io_token.fetch_add(1, Ordering::Relaxed));
    let context = IoContext {
        owner: process.root.0,
        max_in_flight: usize::try_from(process.vm.io_limits().max_concurrent_io)
            .unwrap_or(usize::MAX)
            .max(1),
    };
    // Register and park before handing the request to the backend, so
    // a completion always finds the process parked.
    process.status = ProcessStatus::Blocked(BlockReason::Io(token));
    cx.table.add_io_waiter(token, pid);
    let mut terminations = Terminations::new();
    park(cx, process, &mut terminations);
    drain_terminations(cx, &mut terminations);

    // Cancelled while parking: never start the request.
    if !cx.table.has_io_waiter(token) {
        return;
    }
    match cx.io.register_for(token, request, context) {
        Ok(()) => {
            // Cancelled before the backend knew the token: release it.
            if !cx.table.has_io_waiter(token) {
                cx.io.cancel(token);
            }
        }
        Err(message) => {
            if cx.table.take_io_waiter(token).is_some()
                && let Some(process) = cx.table.take_blocked(
                    pid,
                    |reason| matches!(reason, BlockReason::Io(t) if *t == token),
                )
            {
                terminate_process(
                    cx,
                    process,
                    ChildOutcome::Err(ProcessFailure::runtime(message)),
                );
            }
        }
    }
}

pub(super) fn handle_io_completion(cx: Ctx<'_>, token: IoToken, result: IoResult) {
    let Some(pid) = cx.table.take_io_waiter(token) else {
        // Cancelled, or not ours: drop the late result.
        return;
    };

    let Some(mut process) = cx.table.take_blocked(
        pid,
        |reason| matches!(reason, BlockReason::Io(t) if *t == token),
    ) else {
        // Defensive: a registration for a process not waiting on it.
        cx.table.remove_io_waiters_of(pid);
        return;
    };

    let failure = match result {
        IoResult::Ok { value, io_bytes } => {
            match process
                .vm
                .heap
                .charge_io_bytes(io_bytes)
                .map_err(|e| ProcessFailure::runtime(e.to_string()))
                .and_then(|()| deliver_result_to_parent(&mut process.vm, value))
            {
                Ok(()) => {
                    resume(cx, process);
                    return;
                }
                Err(failure) => failure,
            }
        }
        IoResult::Err(msg) => match process.vm.heap.charge_io_bytes(msg.len() as u64) {
            Ok(()) => ProcessFailure::runtime(msg),
            Err(err) => ProcessFailure::runtime(err.to_string()),
        },
    };
    terminate_process(cx, process, ChildOutcome::Err(failure));
}

/// Drop the I/O wait of an owned process and cancel its request.
pub(super) fn cancel_io_wait(cx: Ctx<'_>, token: IoToken) {
    cx.table.take_io_waiter(token);
    cx.io.cancel(token);
}
