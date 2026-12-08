//! Multi-threaded runtime: N worker threads executing hiko processes in parallel.
//!
//! # Ownership model
//!
//! A process is owned by exactly one party at a time:
//!
//! - a worker, while it runs a slice (the process is out of the table);
//! - the table, while it is runnable and queued, or blocked;
//! - whoever removed it from the table with `ProcessTable::take_runnable` or
//!   `ProcessTable::take_blocked` to change its state.
//!
//! State changes happen only on an owned process. A blocked process is put back
//! with `lifecycle::park`, a runnable one with `lifecycle::resume`.
//! A terminating process goes through `lifecycle::terminate_process`. It
//! records the outcome (a tombstone for a child, a terminal status for a root),
//! cancels its children, reaps their unconsumed tombstones, and wakes its waiters.
//!
//! # Wake protocol
//!
//! A process that blocks on a child (await, wait_any) or on I/O first
//! registers itself in `waiters`, `any_waiters` or `io_waiters`, then parks
//! itself, then rechecks whether the awaited child already terminated. A
//! terminating child marks itself terminal first and only then reads the
//! registrations. Whichever side comes second sees the other, so a wakeup
//! cannot be lost. A waker that finds the waiter not yet parked leaves the
//! registration in place; the waiter's own recheck then delivers the result.
//! Registrations are removed by the party that delivers, or when the waiter
//! terminates.
//!
//! Cancellation of a process that is out of the table is recorded in
//! `pending_cancels`. The owner observes it when it next parks the process
//! (see `lifecycle::park`) or when a worker next dequeues it.

mod joins;
mod lifecycle;
mod process_table;
mod worker;

use std::sync::Arc;

use hiko_compile::chunk::CompiledProgram;

use self::lifecycle::fail_deadlocked;
use self::process_table::ProcessTable;
use self::worker::{handle_io_completion, worker_loop};
use crate::io_backend::{IoBackend, ThreadPoolIoBackend};
use crate::process::{Pid, Process, ProcessFailure, ProcessStatus};
use crate::scheduler::{FifoScheduler, Scheduler};
use crate::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use crate::vm::VM;

/// Borrowed runtime services passed to every lifecycle transition.
#[derive(Clone, Copy)]
struct Ctx<'a> {
    table: &'a ProcessTable,
    scheduler: &'a dyn Scheduler,
    io: &'a dyn IoBackend,
}

/// Multi-threaded hiko runtime.
pub struct ThreadedRuntime {
    active_workers: Arc<AtomicUsize>,
    /// Number of slices ever started. Lets the monitor detect a slice that
    /// started while it was scanning the process table.
    slices_started: Arc<AtomicU64>,
    next_io_token: Arc<AtomicU64>,
    table: Arc<ProcessTable>,
    scheduler: Arc<dyn Scheduler>,
    io_backend: Arc<dyn IoBackend>,
    num_workers: usize,
}

impl ThreadedRuntime {
    pub fn new(num_workers: usize) -> Self {
        let num_workers = num_workers.max(1);
        Self {
            active_workers: Arc::new(AtomicUsize::new(0)),
            slices_started: Arc::new(AtomicU64::new(0)),
            next_io_token: Arc::new(AtomicU64::new(1)),
            table: Arc::new(ProcessTable::new()),
            scheduler: Arc::new(FifoScheduler::new(1000)),
            io_backend: Arc::new(ThreadPoolIoBackend::new(num_workers.max(2))),
            num_workers,
        }
    }

    pub fn with_io_backend(mut self, backend: Arc<dyn IoBackend>) -> Self {
        self.io_backend = backend;
        self
    }

    fn new_pid(&self) -> Pid {
        self.table.alloc_pid()
    }

    fn ctx(&self) -> Ctx<'_> {
        Ctx {
            table: &self.table,
            scheduler: &*self.scheduler,
            io: &*self.io_backend,
        }
    }

    pub fn spawn_root(&self, program: CompiledProgram) -> Pid {
        self.spawn_root_vm(VM::new(program))
    }

    pub fn spawn_root_vm(&self, mut vm: VM) -> Pid {
        vm.enable_output_capture();
        vm.set_async_io(true);
        self.insert_root(vm)
    }

    /// Publish an already-configured root VM.
    fn insert_root(&self, vm: VM) -> Pid {
        let pid = self.new_pid();
        self.table.insert(Process::new(pid, vm, None));
        self.scheduler.enqueue(pid);
        pid
    }

    pub fn failure(&self, pid: Pid) -> Option<ProcessFailure> {
        self.table
            .processes
            .get(&pid)
            .and_then(|process| match &process.status {
                ProcessStatus::Failed(failure) => Some(failure.clone()),
                _ => None,
            })
    }

    #[cfg(test)]
    pub fn check_invariants(&self) -> Result<(), String> {
        self.table.check_invariants()
    }

    /// Run all processes to completion using N worker threads.
    pub fn run_to_completion(&self) -> Result<Vec<String>, String> {
        let handles: Vec<_> = (0..self.num_workers)
            .map(|_| {
                let table = Arc::clone(&self.table);
                let scheduler = Arc::clone(&self.scheduler);
                let next_io_token = Arc::clone(&self.next_io_token);
                let active_workers = Arc::clone(&self.active_workers);
                let slices_started = Arc::clone(&self.slices_started);
                let io_backend = Arc::clone(&self.io_backend);

                std::thread::spawn(move || {
                    let cx = Ctx {
                        table: &table,
                        scheduler: &*scheduler,
                        io: &*io_backend,
                    };
                    worker_loop(cx, &next_io_token, &active_workers, &slices_started);
                })
            })
            .collect();

        // Monitor: poll I/O completions and check for termination
        let cx = self.ctx();
        loop {
            // Wakes as soon as the backend reports a completion, so a process
            // waiting on I/O does not also wait for the next tick.
            self.io_backend
                .wait_for_completions(std::time::Duration::from_millis(1));

            // Poll I/O backend for completed operations
            let completions = self.io_backend.poll();
            for (token, result) in completions {
                handle_io_completion(cx, token, result);
            }

            // A running process is out of the table, so the table scan alone
            // cannot tell "all done" from "a slice is in flight". Only trust
            // the scan if no slice was active when it began and none started
            // while it ran. Workers bump `active_workers` before
            // `slices_started`, so seeing a slice's start here implies seeing
            // it as active.
            let slices_before = self.slices_started.load(Ordering::SeqCst);
            let idle_before = self.active_workers.load(Ordering::SeqCst) == 0;
            if idle_before
                && self.table.is_all_done_or_blocked()
                && self.slices_started.load(Ordering::SeqCst) == slices_before
                && self.table.io_waiters.is_empty()
            {
                let stuck = self.table.permanently_blocked();
                if stuck.is_empty() {
                    self.scheduler.shutdown();
                    break;
                }
                // Safety net: with correct bookkeeping no process can block
                // forever, because only a parent may await its child. Fail the
                // stuck processes through the normal terminal path so their
                // own waiters observe the failure, then keep running.
                fail_deadlocked(cx, &stuck);
            }
        }

        for h in handles {
            h.join().unwrap();
        }

        Ok(self.table.all_outputs())
    }
}

#[cfg(test)]
impl ThreadedRuntime {
    /// Observable result of `pid` plus any bookkeeping left behind.
    pub(crate) fn lifecycle_report(&self, pid: Pid) -> crate::lifecycle_tests::Report {
        let table = &self.table;
        let mut leftovers = Vec::new();
        let mut note = |name: &str, len: usize| {
            if len > 0 {
                leftovers.push(format!("{name}={len}"));
            }
        };
        note("extra_processes", table.processes.len().saturating_sub(1));
        note("live", table.live.len());
        note("tombstones", table.tombstones.len());
        note("pending_cancels", table.pending_cancels.len());
        note("waiters", table.waiters.len());
        note("any_waiters", table.any_waiters.len());
        note("group_waiters", table.group_waiters.len());
        note("io_waiters", table.io_waiters.len());
        if let Err(message) = table.check_invariants() {
            leftovers.push(message);
        }
        crate::lifecycle_tests::Report {
            output: table.get_output(pid),
            status: table
                .processes
                .get(&pid)
                .map(|process| format!("{:?}", process.status))
                .unwrap_or_else(|| "<missing>".into()),
            leftovers,
        }
    }

    /// The largest number of tombstones held at any point so far.
    pub(crate) fn max_tombstones(&self) -> usize {
        self.table.max_tombstones.load(Ordering::SeqCst)
    }
}

#[cfg(all(test, loom))]
#[path = "threaded_loom.rs"]
mod loom_tests;

#[cfg(test)]
mod tests;
