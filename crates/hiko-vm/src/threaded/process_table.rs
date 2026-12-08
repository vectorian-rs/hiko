//! Process ownership in the table and consistency checks for its indexes.

use std::sync::Arc;

use crate::io_backend::IoToken;
use crate::process::{BlockReason, ChildRecord, Pid, Process, ProcessStatus, Scope, ScopeId};
use crate::runtime_ops::ChildState;
#[cfg(test)]
use crate::sync::atomic::AtomicUsize;
use crate::sync::atomic::{AtomicU64, Ordering};
use crate::sync::{DashMap, DashSet};

/// Thread-safe process table using DashMap for fine-grained locking.
pub(super) struct ProcessTable {
    /// Runnable and blocked processes, plus terminated root processes.
    /// A process that a worker is executing is temporarily absent.
    pub(super) processes: DashMap<Pid, Process>,
    /// Every process that has not terminated, including executing ones.
    pub(super) live: DashSet<Pid>,
    /// Outcomes of terminated children that their parent has not consumed.
    pub(super) tombstones: DashMap<Pid, ChildRecord>,
    /// Live processes with a cancellation request that their owner has not
    /// observed yet, because the process was out of the table.
    pub(super) pending_cancels: DashSet<Pid>,
    /// child pid -> processes blocked in `await` on it.
    pub(super) waiters: DashMap<Pid, Vec<Pid>>,
    /// child pid -> processes blocked in `wait_any` on a list containing it.
    pub(super) any_waiters: DashMap<Pid, Vec<Pid>>,
    /// One wake registration per positively-owned group/cleanup member.
    pub(super) group_waiters: DashMap<Pid, Arc<crate::runtime_ops::GroupInbox>>,
    /// I/O token -> process blocked on it.
    pub(super) io_waiters: DashMap<IoToken, Pid>,
    #[allow(dead_code)] // scaffolding for structured concurrency
    scopes: DashMap<ScopeId, Scope>,
    next_pid: AtomicU64,
    /// Largest tombstone count ever observed after a tombstone insert.
    #[cfg(test)]
    pub(super) max_tombstones: AtomicUsize,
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
            max_tombstones: AtomicUsize::new(0),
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
pub(super) enum NotTaken {
    /// Out of the table but live: about to park, or owned by another party.
    InFlight,
    /// Not waiting for this event: the registration is stale.
    Stale,
}
