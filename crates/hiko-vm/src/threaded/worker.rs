//! VM slice dispatch and I/O registration and completion.

use super::Ctx;
use super::joins::{handle_await, handle_await_all, handle_wait_any};
use super::lifecycle::{
    Terminations, drain_terminations, handle_cancel, park, resume, terminate_process,
};
use super::process_table::ProcessTable;
use crate::io_backend::{IoContext, IoResult, IoToken};
use crate::process::{
    AwaitKind, BlockReason, ChildOutcome, Pid, Process, ProcessFailure, ProcessStatus,
};
use crate::runtime_ops::deliver_result_to_parent;
use crate::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use crate::value::Value;
use crate::vm::RunResult;

pub(super) fn worker_loop(
    cx: Ctx<'_>,
    next_io_token: &AtomicU64,
    active_workers: &AtomicUsize,
    slices_started: &AtomicU64,
) {
    struct ActiveSlice<'a>(&'a AtomicUsize);

    impl Drop for ActiveSlice<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    loop {
        let pid = match cx.scheduler.dequeue() {
            Some(pid) => pid,
            None => return,
        };

        active_workers.fetch_add(1, Ordering::SeqCst);
        slices_started.fetch_add(1, Ordering::SeqCst);
        let _active_slice = ActiveSlice(active_workers);

        let reductions = cx.scheduler.reductions(pid);
        let Some(mut process) = cx.table.take_runnable(pid) else {
            continue;
        };

        // Cooperative cancellation is owned by the VM. A concurrent cancel
        // request can only mark intent here; the interpreter observes it at the
        // next slice boundary and returns `RunResult::Cancelled`.
        if cx.table.pending_cancels.remove(&pid).is_some() {
            process.vm.request_cancellation();
        }

        let result = process.vm.run_slice(reductions);
        handle_slice_result(cx, process, result, next_io_token);
    }
}

fn handle_slice_result(
    cx: Ctx<'_>,
    mut process: Process,
    result: RunResult,
    next_io_token: &AtomicU64,
) {
    let pid = process.pid;
    match result {
        RunResult::Done => {
            let outcome = if process.parent.is_some() {
                child_result(&mut process)
            } else {
                ChildOutcome::Ok(crate::sendable::SendableValue::Unit)
            };
            terminate_process(cx, process, outcome);
        }
        RunResult::Yielded => resume(cx, process),
        RunResult::Failed(failure) => {
            terminate_process(cx, process, ChildOutcome::Err(failure));
        }
        RunResult::Spawn {
            proto_idx,
            captures,
        } => {
            match crate::runtime_ops::create_child_vm_from_parent(&process.vm, proto_idx, captures)
            {
                Ok(child_vm) => {
                    let child_pid = cx.table.alloc_pid();
                    process.children.insert(child_pid);
                    cx.table.insert(
                        Process::new(child_pid, child_vm, Some(pid)).with_root(process.root),
                    );
                    cx.scheduler.enqueue(child_pid);

                    process.vm.stack.pop();
                    process.vm.push_value(Value::Pid(child_pid.0));
                    resume(cx, process);
                }
                Err(failure) => {
                    terminate_process(cx, process, ChildOutcome::Err(failure));
                }
            }
        }
        RunResult::Await(child_pid_val) => {
            handle_await(cx, process, Pid(child_pid_val), AwaitKind::Raw);
        }
        RunResult::AwaitResult(child_pid_val) => {
            handle_await(cx, process, Pid(child_pid_val), AwaitKind::Result);
        }
        RunResult::AwaitAll(admission) => handle_await_all(cx, process, admission),
        RunResult::Cancel(child_pid_val) => {
            handle_cancel(cx, process, Pid(child_pid_val));
        }
        RunResult::WaitAny(child_pid_vals) => {
            let child_pids = child_pid_vals.into_iter().map(Pid).collect();
            handle_wait_any(cx, process, child_pids);
        }
        RunResult::Io(request) => {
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
            cx.table.io_waiters.insert(token, pid);
            let mut terminations = Terminations::new();
            park(cx, process, &mut terminations);
            drain_terminations(cx, &mut terminations);

            // Cancelled while parking: never start the request.
            if !cx.table.io_waiters.contains_key(&token) {
                return;
            }
            match cx.io.register_for(token, request, context) {
                Ok(()) => {
                    // Cancelled before the backend knew the token: release it.
                    if !cx.table.io_waiters.contains_key(&token) {
                        cx.io.cancel(token);
                    }
                }
                Err(message) => {
                    if cx.table.io_waiters.remove(&token).is_some()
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
        RunResult::Cancelled => {
            terminate_process(cx, process, ChildOutcome::Err(ProcessFailure::Cancelled));
        }
    }
}

/// Serialize the final value of a finished child for its parent.
fn child_result(process: &mut Process) -> ChildOutcome {
    let val = process.vm.stack.last().copied().unwrap_or(Value::Unit);
    match process
        .vm
        .heap
        .charge_host_work(crate::sendable::SENDABLE_BOUNDARY_BASE_HOST_WORK)
        .map_err(ProcessFailure::runtime)
        .and_then(|()| {
            crate::sendable::serialize(val, &process.vm.heap)
                .map_err(|e| ProcessFailure::runtime(format!("child result not sendable: {e}")))
        })
        .and_then(|sv| {
            process
                .vm
                .heap
                .charge_host_work(crate::sendable::host_work_for_sendable(&sv))
                .map_err(ProcessFailure::runtime)?;
            Ok(sv)
        }) {
        Ok(sv) => ChildOutcome::Ok(sv),
        Err(failure) => ChildOutcome::Err(failure),
    }
}

// --- I/O completion ------------------------------------------------------------

pub(super) fn handle_io_completion(cx: Ctx<'_>, token: IoToken, result: IoResult) {
    let Some((_, pid)) = cx.table.io_waiters.remove(&token) else {
        // Cancelled, or not ours: drop the late result.
        return;
    };

    let Some(mut process) = cx.table.take_blocked(
        pid,
        |reason| matches!(reason, BlockReason::Io(t) if *t == token),
    ) else {
        // Defensive: a registration for a process not waiting on it.
        remove_io_waiters_for_pid(cx.table, pid);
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

fn remove_io_waiters_for_pid(table: &ProcessTable, pid: Pid) {
    let tokens: Vec<IoToken> = table
        .io_waiters
        .iter()
        .filter(|entry| *entry.value() == pid)
        .map(|entry| *entry.key())
        .collect();
    for token in tokens {
        table.io_waiters.remove(&token);
    }
}
