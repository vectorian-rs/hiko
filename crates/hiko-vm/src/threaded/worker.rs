//! VM slice dispatch.

use super::Ctx;
use super::io::block_on_io;
use super::joins::{handle_await, handle_await_all, handle_wait_any};
use super::lifecycle::{handle_cancel, resume, terminate_process};
use crate::process::{AwaitKind, ChildOutcome, Pid, Process, ProcessFailure};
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
        if cx.table.take_cancel_request(pid) {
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
        RunResult::Io(request) => block_on_io(cx, process, request, next_io_token),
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
            crate::sendable::prepare_transfer(val, &mut process.vm.heap)
                .map_err(ProcessFailure::runtime)?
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
