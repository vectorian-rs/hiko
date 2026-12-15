//! Multi-threaded runtime: N worker threads executing hiko processes in parallel.
//!
//! # Ownership model
//!
//! A process is owned by exactly one party at a time:
//!
//! - a worker, while it runs a slice (the process is out of the table);
//! - the table, while it is runnable and queued, or blocked;
//! - whoever removed it from the table with [`ProcessTable::take_runnable`] or
//!   [`ProcessTable::take_blocked`] to change its state.
//!
//! State changes happen only on an owned process. A blocked process is put back
//! with [`park`], a runnable one with [`resume`], and a terminating one is
//! handed to [`terminate_process`], the only place that makes a process
//! terminal. `terminate_process` records the outcome (a tombstone for a child,
//! a terminal status for a root), cancels the process's children, reaps their
//! unconsumed tombstones, and wakes every process waiting on it.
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
//! (see [`park`]) or when a worker next dequeues it.

use std::sync::Arc;

use crate::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use crate::sync::{DashMap, DashSet};

use crate::io_backend::{IoBackend, IoContext, IoResult, IoToken, ThreadPoolIoBackend};
use crate::process::{
    AwaitKind, BlockReason, ChildOutcome, ChildRecord, Pid, Process, ProcessFailure, ProcessStatus,
    Scope, ScopeId,
};
use crate::runtime_ops::{ChildState, dedup_pids, deliver_await_outcome, deliver_result_to_parent};
use crate::scheduler::{FifoScheduler, Scheduler};
use crate::value::Value;
use crate::vm::{RunResult, VM};
use hiko_compile::chunk::CompiledProgram;

/// Thread-safe process table using DashMap for fine-grained locking.
struct ProcessTable {
    /// Runnable and blocked processes, plus terminated root processes.
    /// A process that a worker is executing is temporarily absent.
    processes: DashMap<Pid, Process>,
    /// Every process that has not terminated, including executing ones.
    live: DashSet<Pid>,
    /// Outcomes of terminated children that their parent has not consumed.
    tombstones: DashMap<Pid, ChildRecord>,
    /// Live processes with a cancellation request that their owner has not
    /// observed yet, because the process was out of the table.
    pending_cancels: DashSet<Pid>,
    /// child pid -> processes blocked in `await` on it.
    waiters: DashMap<Pid, Vec<Pid>>,
    /// child pid -> processes blocked in `wait_any` on a list containing it.
    any_waiters: DashMap<Pid, Vec<Pid>>,
    /// One wake registration per positively-owned group/cleanup member.
    group_waiters: DashMap<Pid, Arc<crate::runtime_ops::GroupInbox>>,
    /// I/O token -> process blocked on it.
    io_waiters: DashMap<IoToken, Pid>,
    #[allow(dead_code)] // scaffolding for structured concurrency
    scopes: DashMap<ScopeId, Scope>,
    next_pid: AtomicU64,
    /// Largest tombstone count ever observed after a tombstone insert.
    #[cfg(test)]
    max_tombstones: AtomicUsize,
}

impl ProcessTable {
    fn new() -> Self {
        Self {
            processes: DashMap::new(),
            live: DashSet::new(),
            tombstones: DashMap::new(),
            pending_cancels: DashSet::new(),
            waiters: DashMap::new(),
            any_waiters: DashMap::new(),
            group_waiters: DashMap::new(),
            io_waiters: DashMap::new(),
            scopes: DashMap::new(),
            next_pid: AtomicU64::new(1),
            #[cfg(test)]
            max_tombstones: AtomicUsize::new(0),
        }
    }

    fn alloc_pid(&self) -> Pid {
        Pid(self.next_pid.fetch_add(1, Ordering::SeqCst))
    }

    /// Publish a new, runnable process. The caller enqueues it.
    fn insert(&self, process: Process) {
        self.live.insert(process.pid);
        self.processes.insert(process.pid, process);
    }

    /// Take a runnable process out of the table to run it. Stale queue
    /// entries (the process is blocked, terminal, or gone) yield `None`.
    fn take_runnable(&self, pid: Pid) -> Option<Process> {
        self.processes
            .remove_if(&pid, |_, process| process.is_runnable())
            .map(|(_, process)| process)
    }

    /// Take a blocked process out of the table if its block reason matches.
    fn take_blocked(&self, pid: Pid, pred: impl Fn(&BlockReason) -> bool) -> Option<Process> {
        self.processes
            .remove_if(&pid, |_, process| match &process.status {
                ProcessStatus::Blocked(reason) => pred(reason),
                _ => false,
            })
            .map(|(_, process)| process)
    }

    /// Take a process that is registered as a waiter, for delivery.
    fn take_waiter(
        &self,
        pid: Pid,
        pred: impl Fn(&BlockReason) -> bool,
    ) -> Result<Process, NotTaken> {
        loop {
            if let Some(process) = self.take_blocked(pid, &pred) {
                return Ok(process);
            }
            match self.processes.get(&pid) {
                // It was parked after our attempt; try again.
                Some(process) if matches!(&process.status, ProcessStatus::Blocked(reason) if pred(reason)) =>
                {
                    continue;
                }
                // In the table but not waiting for this: the registration is stale.
                Some(_) => return Err(NotTaken::Stale),
                // Out of the table: either about to park (its recheck will
                // deliver), or owned by another party that will handle it.
                None if self.live.contains(&pid) => return Err(NotTaken::InFlight),
                None => return Err(NotTaken::Stale),
            }
        }
    }

    /// Classify `pid` from the point of view of `parent`, which the caller owns.
    fn classify_child(&self, parent: &Process, pid: Pid) -> ChildState {
        if parent.children.contains(&pid) {
            // A terminating child gets its tombstone before it stops being
            // live, so "not live" implies "tombstone present".
            if self.live.contains(&pid) {
                ChildState::Live
            } else {
                ChildState::Terminated
            }
        } else if self.live.contains(&pid)
            || self.tombstones.contains_key(&pid)
            || self.processes.contains_key(&pid)
        {
            ChildState::NotChild
        } else if pid.0 > 0 && pid.0 < self.next_pid.load(Ordering::SeqCst) {
            ChildState::Reaped
        } else {
            ChildState::Unknown
        }
    }

    #[cfg(test)]
    fn get_output(&self, pid: Pid) -> Vec<String> {
        self.processes
            .get(&pid)
            .map(|p| p.vm.get_output().to_vec())
            .unwrap_or_default()
    }

    fn all_outputs(&self) -> Vec<String> {
        let mut out = Vec::new();
        for entry in self.processes.iter() {
            out.extend(entry.value().vm.get_output().iter().cloned());
        }
        out
    }

    fn is_all_done_or_blocked(&self) -> bool {
        self.processes
            .iter()
            .all(|e| e.is_done() || matches!(e.status, ProcessStatus::Blocked(_)))
    }

    /// Processes blocked on another process with no runnable process and no
    /// pending I/O left to wake them.
    fn permanently_blocked(&self) -> Vec<Pid> {
        if !self.io_waiters.is_empty() || self.processes.iter().any(|e| e.is_runnable()) {
            return Vec::new();
        }
        self.processes
            .iter()
            .filter(|e| {
                matches!(
                    e.status,
                    ProcessStatus::Blocked(BlockReason::Await { .. })
                        | ProcessStatus::Blocked(BlockReason::WaitAny(_))
                        | ProcessStatus::Blocked(BlockReason::JoinGroup(_))
                )
            })
            .map(|e| *e.key())
            .collect()
    }

    /// Check the bookkeeping invariants. Only meaningful while no worker is
    /// executing a slice, for example after `run_to_completion`.
    #[cfg(test)]
    fn check_invariants(&self) -> Result<(), String> {
        let known = |pid: &Pid| self.live.contains(pid) || self.tombstones.contains_key(pid);

        for entry in self.waiters.iter() {
            let child_pid = *entry.key();
            if !known(&child_pid) {
                return Err(format!("waiters contains unknown child {child_pid:?}"));
            }
            for waiter_pid in entry.value() {
                let Some(waiter) = self.processes.get(waiter_pid) else {
                    return Err(format!(
                        "waiter {waiter_pid:?} registered for {child_pid:?} is missing"
                    ));
                };
                match &waiter.status {
                    ProcessStatus::Blocked(BlockReason::Await { child, .. })
                        if *child == child_pid => {}
                    status => {
                        return Err(format!(
                            "waiter {waiter_pid:?} registered for {child_pid:?} but has status {status:?}"
                        ));
                    }
                }
            }
        }

        for entry in self.any_waiters.iter() {
            let child_pid = *entry.key();
            if !known(&child_pid) {
                return Err(format!("any_waiters contains unknown child {child_pid:?}"));
            }
            for waiter_pid in entry.value() {
                let Some(waiter) = self.processes.get(waiter_pid) else {
                    return Err(format!(
                        "wait-any waiter {waiter_pid:?} registered for {child_pid:?} is missing"
                    ));
                };
                match &waiter.status {
                    ProcessStatus::Blocked(BlockReason::WaitAny(child_pids))
                        if child_pids.contains(&child_pid) => {}
                    status => {
                        return Err(format!(
                            "wait-any waiter {waiter_pid:?} registered for {child_pid:?} but has status {status:?}"
                        ));
                    }
                }
            }
        }

        for entry in self.group_waiters.iter() {
            let child_pid = *entry.key();
            let inbox = entry.value();
            if !known(&child_pid) {
                return Err(format!(
                    "group_waiters contains unknown child {child_pid:?}"
                ));
            }
            let Some(parent) = self.processes.get(&inbox.parent) else {
                return Err(format!(
                    "group waiter {:?} registered for {child_pid:?} is missing",
                    inbox.parent
                ));
            };
            match &parent.status {
                ProcessStatus::Blocked(BlockReason::JoinGroup(id)) if *id == inbox.id => {}
                status => {
                    return Err(format!(
                        "group waiter {:?} registered for {child_pid:?} but has status {status:?}",
                        inbox.parent
                    ));
                }
            }
            if !parent
                .join_group
                .as_ref()
                .is_some_and(|group| group.is_pending(child_pid))
            {
                return Err(format!(
                    "group waiter {:?} registered for non-pending {child_pid:?}",
                    inbox.parent
                ));
            }
        }

        for entry in self.io_waiters.iter() {
            let token = *entry.key();
            let pid = *entry.value();
            let Some(process) = self.processes.get(&pid) else {
                return Err(format!("I/O waiter {pid:?} for {token:?} is missing"));
            };
            match &process.status {
                ProcessStatus::Blocked(BlockReason::Io(blocked_token))
                    if *blocked_token == token => {}
                status => {
                    return Err(format!(
                        "I/O waiter {pid:?} registered for {token:?} but has status {status:?}"
                    ));
                }
            }
        }

        for entry in self.tombstones.iter() {
            if !self.live.contains(&entry.value().parent) {
                return Err(format!(
                    "tombstone {:?} outlived its parent {:?}",
                    entry.key(),
                    entry.value().parent
                ));
            }
        }

        for pid in self.pending_cancels.iter() {
            if !self.live.contains(&*pid) {
                return Err(format!("pending cancel for terminated process {:?}", *pid));
            }
        }

        for pid in self.live.iter() {
            match self.processes.get(&*pid) {
                Some(process) if !process.is_done() => {}
                Some(_) => return Err(format!("live process {:?} is terminal", *pid)),
                None => return Err(format!("live process {:?} is missing", *pid)),
            }
        }

        for entry in self.processes.iter() {
            if entry.is_done() && entry.parent.is_some() {
                return Err(format!("terminal child {:?} kept in table", entry.key()));
            }
        }

        Ok(())
    }
}

/// Why `take_waiter` did not return the waiter.
enum NotTaken {
    /// Out of the table but live: about to park, or owned by another party.
    InFlight,
    /// Not waiting for this event: the registration is stale.
    Stale,
}

/// Borrowed runtime services passed to every lifecycle transition.
#[derive(Clone, Copy)]
struct Ctx<'a> {
    table: &'a ProcessTable,
    scheduler: &'a dyn Scheduler,
    io: &'a dyn IoBackend,
}

/// Processes waiting to be terminated. Transitions push here instead of
/// recursing, so cascades (a failure propagating up an await chain, a
/// cancellation propagating down a process tree) run in constant stack.
type Terminations = Vec<(Process, ChildOutcome)>;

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

fn fail_deadlocked(cx: Ctx<'_>, stuck: &[Pid]) {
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

// --- Ownership transitions ---------------------------------------------------

/// Return an owned, runnable process to the table and queue it.
fn resume(cx: Ctx<'_>, mut process: Process) {
    let pid = process.pid;
    process.status = ProcessStatus::Runnable;
    cx.table.processes.insert(pid, process);
    cx.scheduler.enqueue(pid);
}

/// Return an owned, blocked process to the table. Its block registration must
/// already be in place. Observes a cancellation requested while it was owned.
fn park(cx: Ctx<'_>, process: Process, terminations: &mut Terminations) {
    debug_assert!(matches!(process.status, ProcessStatus::Blocked(_)));
    let pid = process.pid;
    cx.table.processes.insert(pid, process);
    if cx.table.pending_cancels.remove(&pid).is_some() {
        try_cancel_in_table(cx, pid, terminations);
    }
}

/// Terminate an owned process. The single entry point for terminal
/// transitions; see [`finish_process`].
fn terminate_process(cx: Ctx<'_>, process: Process, outcome: ChildOutcome) {
    let mut terminations = vec![(process, outcome)];
    drain_terminations(cx, &mut terminations);
}

fn drain_terminations(cx: Ctx<'_>, terminations: &mut Terminations) {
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
fn cancel_pid(cx: Ctx<'_>, pid: Pid, terminations: &mut Terminations) {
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

// --- Worker loop ---------------------------------------------------------------

fn worker_loop(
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

fn handle_io_completion(cx: Ctx<'_>, token: IoToken, result: IoResult) {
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
                .charge_transferred_bytes(io_bytes)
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
        IoResult::CountedErr { message, io_bytes } => {
            match process.vm.heap.charge_transferred_bytes(io_bytes) {
                Ok(()) => ProcessFailure::runtime(message),
                Err(err) => ProcessFailure::runtime(err.to_string()),
            }
        }
        IoResult::Err(msg) => match process.vm.heap.charge_io_bytes(msg.len() as u64) {
            Ok(()) => ProcessFailure::runtime(msg),
            Err(err) => ProcessFailure::runtime(err.to_string()),
        },
    };
    terminate_process(cx, process, ChildOutcome::Err(failure));
}

// --- Process operations ----------------------------------------------------------

fn handle_await(cx: Ctx<'_>, mut parent: Process, child_pid: Pid, await_kind: AwaitKind) {
    let parent_pid = parent.pid;
    let mut terminations = Terminations::new();

    match cx.table.classify_child(&parent, child_pid) {
        ChildState::Live => {
            block_on_child(cx, parent, child_pid, await_kind, &mut terminations);
        }
        ChildState::Terminated => match cx.table.tombstones.remove(&child_pid) {
            Some((_, record)) => {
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
    cx.table
        .waiters
        .entry(child_pid)
        .or_default()
        .push(parent_pid);
    park(cx, parent, terminations);

    if !cx.table.live.contains(&child_pid) {
        wake_join_waiters(cx, child_pid, terminations);
    }
}

fn handle_cancel(cx: Ctx<'_>, mut parent: Process, child_pid: Pid) {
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

fn handle_await_all(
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
        let failed = group.inbox.members.iter().copied().find(|pid| {
            !cx.table.live.contains(pid)
                && cx
                    .table
                    .tombstones
                    .get(pid)
                    .is_some_and(|record| matches!(record.outcome, ChildOutcome::Err(_)))
        });
        if let Some(pid) = failed
            && let Some((_, record)) = cx.table.tombstones.remove(&pid)
        {
            parent.children.remove(&pid);
            group.complete(pid, record.outcome, &mut parent.vm.heap);
        }
    }
    let inbox = group.inbox.clone();
    for pid in group.pending_pids() {
        cx.table.group_waiters.insert(pid, inbox.clone());
    }
    parent.status = ProcessStatus::Blocked(BlockReason::JoinGroup(id));
    parent.join_group = Some(group);
    let mut terminations = Terminations::new();
    park(cx, parent, &mut terminations);
    // Exactly one full recheck after registration, published as a batch and
    // advanced once below. Concurrent notifications queue while the parent is
    // owned; later parks recheck only the inbox.
    for &pid in &inbox.members {
        if !cx.table.live.contains(&pid)
            && let Some((_, waiter)) = cx.table.group_waiters.remove(&pid)
        {
            waiter.publish(pid);
        }
    }
    advance_group(cx, inbox, &mut terminations);
    drain_terminations(cx, &mut terminations);
}

fn notify_group(cx: Ctx<'_>, child: Pid, terminations: &mut Terminations) {
    let Some((_, inbox)) = cx.table.group_waiters.remove(&child) else {
        return;
    };
    inbox.publish(child);
    advance_group(cx, inbox, terminations);
}

fn advance_group(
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
                .tombstones
                .remove(&child)
                .map(|(_, r)| r.outcome)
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

fn handle_wait_any(cx: Ctx<'_>, mut parent: Process, child_pids: Vec<Pid>) {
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
    for &child_pid in &child_pids {
        cx.table
            .any_waiters
            .entry(child_pid)
            .or_default()
            .push(parent_pid);
    }
    let mut terminations = Terminations::new();
    park(cx, parent, &mut terminations);

    if let Some(&finished) = child_pids
        .iter()
        .find(|child_pid| !cx.table.live.contains(child_pid))
    {
        wake_any_waiters(cx, finished, &mut terminations);
    }
    drain_terminations(cx, &mut terminations);
}

// --- Waking ----------------------------------------------------------------------

fn wake_any_waiters(cx: Ctx<'_>, finished_pid: Pid, terminations: &mut Terminations) {
    let Some(waiter_pids) = cx
        .table
        .any_waiters
        .get(&finished_pid)
        .map(|waiters| waiters.clone())
    else {
        return;
    };

    for waiter_pid in waiter_pids {
        let mut waiter = match cx.table.take_waiter(waiter_pid, |reason| {
            matches!(reason, BlockReason::WaitAny(child_pids) if child_pids.contains(&finished_pid))
        }) {
            Ok(waiter) => waiter,
            Err(NotTaken::InFlight) => continue,
            Err(NotTaken::Stale) => {
                remove_stale_waiter(cx.table, &cx.table.any_waiters, finished_pid, waiter_pid);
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
            .find(|child_pid| !cx.table.live.contains(child_pid))
        else {
            park(cx, waiter, terminations);
            continue;
        };

        remove_any_waiter_registration(cx.table, waiter_pid, &child_pids);
        match crate::runtime_ops::deliver_pid_to_parent(&mut waiter.vm, winner) {
            Ok(()) => resume(cx, waiter),
            Err(failure) => terminations.push((waiter, ChildOutcome::Err(failure))),
        }
    }
}

fn wake_join_waiters(cx: Ctx<'_>, finished_pid: Pid, terminations: &mut Terminations) {
    let Some(waiter_pids) = cx
        .table
        .waiters
        .get(&finished_pid)
        .map(|waiters| waiters.clone())
    else {
        return;
    };

    if !cx.table.tombstones.contains_key(&finished_pid) {
        // Reaped: its parent is gone, so nobody can still be waiting.
        cx.table.waiters.remove(&finished_pid);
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
                remove_stale_waiter(cx.table, &cx.table.waiters, finished_pid, waiter_pid);
                continue;
            }
        };
        let ProcessStatus::Blocked(BlockReason::Await { kind, .. }) = waiter.status else {
            unreachable!("take_waiter returned a process not blocked in await");
        };
        remove_waiter(&cx.table.waiters, finished_pid, waiter_pid);

        // Only the parent may await a child, so this waiter is the parent and
        // delivery consumes the tombstone.
        match cx.table.tombstones.remove(&finished_pid) {
            Some((_, record)) => {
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

// --- Registration helpers ----------------------------------------------------------

fn remove_any_waiter_registration(table: &ProcessTable, waiter_pid: Pid, child_pids: &[Pid]) {
    for &child_pid in child_pids {
        remove_waiter(&table.any_waiters, child_pid, waiter_pid);
    }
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

/// Drop a registration that `take_waiter` found stale. A live waiter may
/// already be registered for a different child (a late waker raced with its
/// delivery and it has since blocked again), so only its entry for
/// `finished_pid` goes. A terminated waiter can hold no valid registration.
fn remove_stale_waiter(
    table: &ProcessTable,
    waiters: &DashMap<Pid, Vec<Pid>>,
    finished_pid: Pid,
    waiter_pid: Pid,
) {
    if table.live.contains(&waiter_pid) {
        remove_waiter(waiters, finished_pid, waiter_pid);
    } else {
        remove_waiter_globally(waiters, waiter_pid);
    }
}

fn remove_waiter_globally(waiters: &DashMap<Pid, Vec<Pid>>, waiter_pid: Pid) {
    let child_pids: Vec<Pid> = waiters.iter().map(|entry| *entry.key()).collect();
    for child_pid in child_pids {
        remove_waiter(waiters, child_pid, waiter_pid);
    }
}

fn remove_waiter(waiters: &DashMap<Pid, Vec<Pid>>, child_pid: Pid, waiter_pid: Pid) {
    waiters.remove_if_mut(&child_pid, |_, waiter_pids| {
        waiter_pids.retain(|pid| *pid != waiter_pid);
        waiter_pids.is_empty()
    });
}

#[cfg(all(test, loom))]
#[path = "threaded_loom.rs"]
mod loom_tests;

#[cfg(test)]
mod tests;
