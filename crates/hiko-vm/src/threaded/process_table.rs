//! The process table: process ownership, the wake and cleanup indexes, and
//! their consistency checks. Callers change the indexes only through these
//! methods; the ordering of steps across them stays with the callers.

use std::ops::DerefMut;
use std::sync::Arc;

use crate::extension::ExtensionJob;
use crate::io_backend::IoToken;
use crate::process::{
    BlockReason, ChildOutcome, ChildRecord, Pid, Process, ProcessFailure, ProcessStatus, Scope,
    ScopeId,
};
use crate::runtime_ops::{ChildState, GroupInbox};
use crate::sync::atomic::{AtomicU64, Ordering};
use crate::sync::{DashMap, DashSet};

/// Thread-safe process table using DashMap for fine-grained locking.
pub(super) struct ProcessTable {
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
    group_waiters: DashMap<Pid, Arc<GroupInbox>>,
    /// Keep a cancellation handle even while backend registration is in progress.
    io_waiters: DashMap<IoToken, (Pid, Option<ExtensionJob>)>,
    #[allow(dead_code)] // scaffolding for structured concurrency
    scopes: DashMap<ScopeId, Scope>,
    next_pid: AtomicU64,
    /// Largest tombstone count ever observed after a tombstone insert.
    #[cfg(test)]
    max_tombstones: crate::sync::atomic::AtomicUsize,
}

impl ProcessTable {
    pub(super) fn new() -> Self {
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
            max_tombstones: crate::sync::atomic::AtomicUsize::new(0),
        }
    }

    pub(super) fn alloc_pid(&self) -> Pid {
        Pid(self.next_pid.fetch_add(1, Ordering::SeqCst))
    }

    /// Publish a new, runnable process. The caller enqueues it.
    pub(super) fn insert(&self, process: Process) {
        self.live.insert(process.pid);
        self.processes.insert(process.pid, process);
    }

    /// Take a runnable process out of the table to run it. Stale queue
    /// entries (the process is blocked, terminal, or gone) yield `None`.
    pub(super) fn take_runnable(&self, pid: Pid) -> Option<Process> {
        self.processes
            .remove_if(&pid, |_, process| process.is_runnable())
            .map(|(_, process)| process)
    }

    /// Take a blocked process out of the table if its block reason matches.
    pub(super) fn take_blocked(
        &self,
        pid: Pid,
        pred: impl Fn(&BlockReason) -> bool,
    ) -> Option<Process> {
        self.processes
            .remove_if(&pid, |_, process| match &process.status {
                ProcessStatus::Blocked(reason) => pred(reason),
                _ => false,
            })
            .map(|(_, process)| process)
    }

    /// Take a process that is registered as a waiter, for delivery.
    pub(super) fn take_waiter(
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
    pub(super) fn classify_child(&self, parent: &Process, pid: Pid) -> ChildState {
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

    /// Return an owned process to the table.
    pub(super) fn put(&self, process: Process) {
        self.processes.insert(process.pid, process);
    }

    /// A process in the table, for in-place changes that keep its status.
    pub(super) fn process_mut(&self, pid: Pid) -> Option<impl DerefMut<Target = Process> + '_> {
        self.processes.get_mut(&pid)
    }

    pub(super) fn failure(&self, pid: Pid) -> Option<ProcessFailure> {
        self.processes
            .get(&pid)
            .and_then(|process| match &process.status {
                ProcessStatus::Failed(failure) => Some(failure.clone()),
                _ => None,
            })
    }

    pub(super) fn is_live(&self, pid: Pid) -> bool {
        self.live.contains(&pid)
    }

    /// Stop being live, dropping any cancellation request left unobserved.
    pub(super) fn retire(&self, pid: Pid) {
        self.live.remove(&pid);
        self.pending_cancels.remove(&pid);
    }

    // --- Cancellation requests ---------------------------------------------------

    /// Leave a cancellation request for the owner of an out-of-table process.
    pub(super) fn request_cancel(&self, pid: Pid) {
        self.pending_cancels.insert(pid);
    }

    /// Consume the cancellation request for `pid`, if any.
    pub(super) fn take_cancel_request(&self, pid: Pid) -> bool {
        self.pending_cancels.remove(&pid).is_some()
    }

    // --- Tombstones --------------------------------------------------------------

    /// Publish a terminated child's outcome, reaping it at once if its parent
    /// is no longer live.
    pub(super) fn record_tombstone(&self, pid: Pid, record: ChildRecord) {
        let parent = record.parent;
        self.tombstones.insert(pid, record);
        #[cfg(test)]
        self.max_tombstones
            .fetch_max(self.tombstones.len(), Ordering::SeqCst);
        if !self.live.contains(&parent) {
            self.tombstones.remove(&pid);
        }
    }

    pub(super) fn take_tombstone(&self, pid: Pid) -> Option<ChildRecord> {
        self.tombstones.remove(&pid).map(|(_, record)| record)
    }

    pub(super) fn has_tombstone(&self, pid: Pid) -> bool {
        self.tombstones.contains_key(&pid)
    }

    pub(super) fn has_failed_tombstone(&self, pid: Pid) -> bool {
        self.tombstones
            .get(&pid)
            .is_some_and(|record| matches!(record.outcome, ChildOutcome::Err(_)))
    }

    // --- Await waiters -----------------------------------------------------------

    pub(super) fn add_join_waiter(&self, child: Pid, waiter: Pid) {
        self.waiters.entry(child).or_default().push(waiter);
    }

    pub(super) fn join_waiters_of(&self, child: Pid) -> Option<Vec<Pid>> {
        self.waiters.get(&child).map(|waiters| waiters.clone())
    }

    pub(super) fn remove_join_waiter(&self, child: Pid, waiter: Pid) {
        remove_waiter(&self.waiters, child, waiter);
    }

    pub(super) fn clear_join_waiters(&self, child: Pid) {
        self.waiters.remove(&child);
    }

    pub(super) fn remove_stale_join_waiter(&self, finished: Pid, waiter: Pid) {
        self.remove_stale_waiter(&self.waiters, finished, waiter);
    }

    // --- wait_any waiters --------------------------------------------------------

    pub(super) fn add_any_waiter(&self, waiter: Pid, children: &[Pid]) {
        for &child in children {
            self.any_waiters.entry(child).or_default().push(waiter);
        }
    }

    pub(super) fn any_waiters_of(&self, child: Pid) -> Option<Vec<Pid>> {
        self.any_waiters.get(&child).map(|waiters| waiters.clone())
    }

    pub(super) fn remove_any_waiter(&self, waiter: Pid, children: &[Pid]) {
        for &child in children {
            remove_waiter(&self.any_waiters, child, waiter);
        }
    }

    pub(super) fn remove_stale_any_waiter(&self, finished: Pid, waiter: Pid) {
        self.remove_stale_waiter(&self.any_waiters, finished, waiter);
    }

    /// Drop a registration that `take_waiter` found stale. A live waiter may
    /// already be registered for a different child (a late waker raced with its
    /// delivery and it has since blocked again), so only its entry for
    /// `finished` goes. A terminated waiter can hold no valid registration.
    fn remove_stale_waiter(&self, waiters: &DashMap<Pid, Vec<Pid>>, finished: Pid, waiter: Pid) {
        if self.live.contains(&waiter) {
            remove_waiter(waiters, finished, waiter);
        } else {
            remove_waiter_globally(waiters, waiter);
        }
    }

    // --- Group waiters -----------------------------------------------------------

    pub(super) fn add_group_waiter(&self, child: Pid, inbox: Arc<GroupInbox>) {
        self.group_waiters.insert(child, inbox);
    }

    pub(super) fn take_group_waiter(&self, child: Pid) -> Option<Arc<GroupInbox>> {
        self.group_waiters.remove(&child).map(|(_, inbox)| inbox)
    }

    pub(super) fn remove_group_waiters(&self, children: impl IntoIterator<Item = Pid>) {
        for child in children {
            self.group_waiters.remove(&child);
        }
    }

    // --- I/O waiters -------------------------------------------------------------

    pub(super) fn add_io_waiter(&self, token: IoToken, pid: Pid, job: Option<ExtensionJob>) {
        self.io_waiters.insert(token, (pid, job));
    }

    pub(super) fn has_io_waiter(&self, token: IoToken) -> bool {
        self.io_waiters.contains_key(&token)
    }

    pub(super) fn has_io_waiters(&self) -> bool {
        !self.io_waiters.is_empty()
    }

    pub(super) fn take_io_waiter(&self, token: IoToken) -> Option<Pid> {
        let (_, (pid, job)) = self.io_waiters.remove(&token)?;
        // Outside the map lock: dropping native captures can run arbitrary code.
        // Completed and running jobs have already taken the one-shot closure.
        if let Some(job) = job {
            job.cancel_before_dispatch();
        }
        Some(pid)
    }

    pub(super) fn remove_io_waiters_of(&self, pid: Pid) {
        let tokens: Vec<IoToken> = self
            .io_waiters
            .iter()
            .filter(|entry| entry.value().0 == pid)
            .map(|entry| *entry.key())
            .collect();
        for token in tokens {
            self.take_io_waiter(token);
        }
    }

    #[cfg(test)]
    pub(super) fn get_output(&self, pid: Pid) -> Vec<String> {
        self.processes
            .get(&pid)
            .map(|p| p.vm.get_output().to_vec())
            .unwrap_or_default()
    }

    pub(super) fn all_outputs(&self) -> Vec<String> {
        let mut out = Vec::new();
        for entry in self.processes.iter() {
            out.extend(entry.value().vm.get_output().iter().cloned());
        }
        out
    }

    pub(super) fn is_all_done_or_blocked(&self) -> bool {
        self.processes
            .iter()
            .all(|e| e.is_done() || matches!(e.status, ProcessStatus::Blocked(_)))
    }

    /// Processes blocked on another process with no runnable process and no
    /// pending I/O left to wake them.
    pub(super) fn permanently_blocked(&self) -> Vec<Pid> {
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
    pub(super) fn check_invariants(&self) -> Result<(), String> {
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
            let pid = entry.value().0;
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

/// Raw indexes for white-box tests, which set up and inspect table state
/// directly.
#[cfg(test)]
impl ProcessTable {
    pub(super) fn processes(&self) -> &DashMap<Pid, Process> {
        &self.processes
    }

    pub(super) fn live(&self) -> &DashSet<Pid> {
        &self.live
    }

    pub(super) fn tombstones(&self) -> &DashMap<Pid, ChildRecord> {
        &self.tombstones
    }

    pub(super) fn pending_cancels(&self) -> &DashSet<Pid> {
        &self.pending_cancels
    }

    pub(super) fn waiters(&self) -> &DashMap<Pid, Vec<Pid>> {
        &self.waiters
    }

    pub(super) fn any_waiters(&self) -> &DashMap<Pid, Vec<Pid>> {
        &self.any_waiters
    }

    pub(super) fn group_waiters(&self) -> &DashMap<Pid, Arc<GroupInbox>> {
        &self.group_waiters
    }

    pub(super) fn io_waiters(&self) -> &DashMap<IoToken, (Pid, Option<ExtensionJob>)> {
        &self.io_waiters
    }

    /// The largest number of tombstones held at any point so far.
    pub(super) fn max_tombstones(&self) -> usize {
        self.max_tombstones.load(Ordering::SeqCst)
    }
}

/// Why `take_waiter` did not return the waiter.
pub(super) enum NotTaken {
    /// Out of the table but live: about to park, or owned by another party.
    InFlight,
    /// Not waiting for this event: the registration is stale.
    Stale,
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
