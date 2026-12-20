//! Abstract I/O backend trait for async operations.
//!
//! The runtime suspends a process when it requests I/O, registers the
//! request with the backend, and resumes the process when the backend
//! reports completion. No worker thread is blocked during I/O.

#[cfg(all(test, feature = "builtin-filesystem"))]
use hiko_std_native::filesystem::open_beneath;
#[cfg(feature = "builtin-filesystem")]
use hiko_std_native::filesystem::read_text_in;
use hiko_std_native::io::ReadFailure;
#[cfg(test)]
use hiko_std_native::io::read_text_from;
use hiko_std_native::io::{TextRead, read_text_file};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(feature = "builtin-http")]
use crate::builtins::json_value_to_sendable;
#[cfg(feature = "builtin-filesystem")]
use crate::heap::CapFsCandidate;
use crate::io_limits::{HttpTimeouts, ReadLimit};
use crate::sendable::SendableValue;
use hiko_builtin_meta::FilesystemError;

/// Opaque token identifying an I/O operation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct IoToken(pub u64);

#[cfg(feature = "builtin-http")]
type HttpUri = hiko_common::Uri;
#[cfg(not(feature = "builtin-http"))]
type HttpUri = String;

#[cfg(feature = "builtin-http")]
use hiko_std_native::http;
pub use hiko_std_native::io::HttpResponseFormat;

/// One shared reservation per request, including any backend queue copies.
/// Dropping a request is not proof that the transport consumed nothing.
/// Keep unknown transfers charged, including for legacy backends.
#[derive(Debug)]
pub struct UploadReservation {
    budget: Option<Arc<crate::budget::SharedBudget>>,
    state: Mutex<UploadState>,
}

#[derive(Debug, Default)]
enum Dispatch {
    #[default]
    Queued,
    Cancelled,
    Started,
}

#[derive(Debug)]
struct UploadState {
    dispatch: Dispatch,
    pending: u64,
    unread: u64,
    // Each replacement inherits the pending debit. Without a sibling using
    // the old counter there is nothing to refund there.
    replacements: Vec<std::sync::Weak<crate::budget::SharedBudget>>,
}

impl UploadReservation {
    #[cfg(feature = "builtin-http")]
    pub(crate) fn new(budget: Option<Arc<crate::budget::SharedBudget>>, bytes: u64) -> Arc<Self> {
        Arc::new(Self {
            budget,
            state: Mutex::new(UploadState {
                dispatch: Dispatch::Queued,
                pending: bytes,
                unread: 0,
                replacements: Vec::new(),
            }),
        })
    }

    pub(crate) fn include_replacement(&self, budget: &Arc<crate::budget::SharedBudget>) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.pending == 0 {
            // Settlement won the race, but local usage still includes the debit
            // until the VM receives the completion.
            budget.refund(state.unread);
        } else {
            let meters = &mut state.replacements;
            if meters.len() == meters.capacity() {
                // Leave at least one free slot per survivor so a long-lived
                // sibling cannot force a full scan on each replacement.
                meters.retain(|b| b.strong_count() != 0);
                meters.reserve(meters.len());
            }
            meters.push(Arc::downgrade(budget));
        }
    }

    // Waiter removal alone cannot prove that a custom backend sent nothing.
    // Mark cancellation here; only the backend can return an unused debit.
    fn cancel(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(state.dispatch, Dispatch::Queued) {
            state.dispatch = Dispatch::Cancelled;
        }
    }

    /// Claim this upload once immediately before transport. On failure, return
    /// the receipt with a cancellation error without sending the request.
    pub fn begin_dispatch(&self) -> Result<(), UploadReceipt> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.pending == 0 || matches!(state.dispatch, Dispatch::Started) {
            return Err(UploadReceipt(0));
        }
        if matches!(state.dispatch, Dispatch::Cancelled) {
            drop(state);
            return Err(self.undispatched());
        }
        state.dispatch = Dispatch::Started;
        Ok(())
    }

    /// Settle once after transport, before reading the response body, even
    /// on cancellation. Pass only known unread bytes (zero if fully sent).
    /// For an exclusively owned, unsent request that needs a completion,
    /// pass the full body length. See [IoBackend::register].
    pub fn settle(&self, unread: u64) -> UploadReceipt {
        self.settle_for_response(unread).0
    }

    // Snapshot the current meter at settlement, before draining the list of
    // replacement meters that inherited the debit.
    fn settle_for_response(&self, unread: u64) -> (UploadReceipt, Option<u64>) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.pending == 0 {
            return (UploadReceipt(0), Some(0));
        }
        let unread = unread.min(std::mem::take(&mut state.pending));
        state.unread = unread;
        if let Some(budget) = &self.budget {
            budget.refund(unread);
        }
        let mut current = self.budget.clone();
        for replacement in std::mem::take(&mut state.replacements) {
            if let Some(budget) = replacement.upgrade() {
                budget.refund(unread);
                current = Some(budget);
            }
        }
        (UploadReceipt(unread), current.map(|b| b.remaining()))
    }

    fn undispatched(&self) -> UploadReceipt {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(state.dispatch, Dispatch::Started) {
            return UploadReceipt(0);
        }
        state.dispatch = Dispatch::Cancelled;
        drop(state);
        self.settle(u64::MAX)
    }
}

/// The VM-local adjustment for an already settled shared reservation.
pub struct UploadReceipt(u64);

impl UploadReceipt {
    /// Wrap the completion returned by the backend to reconcile local usage.
    pub fn complete(self, result: IoResult) -> IoResult {
        if self.0 == 0 {
            return result;
        }
        IoResult::Upload(UploadCompletion {
            unread: self.0,
            result: Box::new(result),
        })
    }
}

/// Only the cancellation handle crosses the waiter map, never the request body.
pub(crate) enum IoCancellation {
    Extension(crate::extension::ExtensionJob),
    Exec(crate::vm::ExecJob),
    Upload(Arc<UploadReservation>),
}

impl IoCancellation {
    pub(crate) fn cancel(self) {
        match self {
            Self::Extension(job) => job.cancel_before_dispatch(),
            Self::Exec(job) => job.cancel(),
            Self::Upload(upload) => upload.cancel(),
        }
    }
}

impl IoRequest {
    pub(crate) fn cancellation(&self) -> Option<IoCancellation> {
        match self {
            Self::Exec(job) => Some(IoCancellation::Exec(job.clone())),
            Self::Extension(job) => Some(IoCancellation::Extension(job.clone())),
            _ => self.upload().cloned().map(IoCancellation::Upload),
        }
    }

    fn extension_job(&self) -> Option<crate::extension::ExtensionJob> {
        match self {
            Self::Extension(job) => Some(job.clone()),
            _ => None,
        }
    }

    fn upload(&self) -> Option<&Arc<UploadReservation>> {
        match self {
            Self::Http { reservation, .. } => reservation.as_ref(),
            _ => None,
        }
    }

    /// Abandon a queued extension job or upload. A worker that already
    /// took a job keeps its permit; running uploads must settle normally.
    pub fn cancel_before_dispatch(&self) {
        self.abandon(None);
    }

    /// Reconcile local usage only when the originating VM still owns the request.
    pub(crate) fn abandon(&self, heap: Option<&mut crate::heap::Heap>) {
        if let Self::Extension(job) = self {
            job.cancel_before_dispatch();
        }
        if let Some(upload) = self.upload() {
            let receipt = upload.undispatched();
            if let Some(heap) = heap {
                heap.release_unwritten_upload(receipt.0);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum IoRequest {
    /// Delay for a duration (async sleep).
    Sleep(Duration),
    /// An owned command, authorized and pinned by the VM before suspension.
    Exec(crate::vm::ExecJob),
    /// HTTP GET request. Returns (status, headers, body).
    HttpGet {
        url: HttpUri,
        max_response: ReadLimit,
        timeouts: HttpTimeouts,
    },
    /// Full HTTP request. Returns (status, headers, body).
    Http {
        method: String,
        url: HttpUri,
        headers: Vec<(String, String)>,
        body: String,
        reservation: Option<Arc<UploadReservation>>,
        format: HttpResponseFormat,
        max_response: ReadLimit,
        timeouts: HttpTimeouts,
    },
    /// Read a UTF-8 file by ambient path. Completes with a
    /// `(string, Filesystem.error) Result.result`.
    ReadFile { path: String, max_bytes: ReadLimit },
    /// The same read through preopened directory capabilities.
    #[cfg(feature = "builtin-filesystem")]
    CapReadFile {
        candidates: Vec<CapFsCandidate>,
        /// The next configured folder failed to open. Only reached on all misses.
        preopen_error: Option<std::io::ErrorKind>,
        path: String,
        max_bytes: ReadLimit,
    },
    /// The job of an async extension builtin.
    Extension(crate::extension::ExtensionJob),
}

/// Result of a completed I/O operation.
#[derive(Debug, Clone)]
pub enum IoResult {
    /// The value to resume the process with. A typed `Result.Err` is a value
    /// too: its bytes are charged before the process sees it.
    Ok { value: SendableValue, io_bytes: u64 },
    /// Unconsumed part of a pre-admitted HTTP upload.
    Upload(UploadCompletion),
    /// Extension output size is an estimate, not a completed byte transfer.
    Estimated { value: SendableValue, io_bytes: u64 },
    /// A terminal file read; retain the prior diagnostic precedence on resume.
    ReadErr { message: String, io_bytes: u64 },
    /// A terminal failure after a measured transfer, e.g. a decoder guard.
    CountedErr { message: String, io_bytes: u64 },
    /// The operation stops the process, with this message.
    Err(String),
}

#[derive(Debug, Clone)]
pub struct UploadCompletion {
    unread: u64,
    result: Box<IoResult>,
}

impl IoResult {
    pub(crate) fn deliver(
        self,
        heap: &mut crate::heap::Heap,
        builtin: Option<&str>,
    ) -> Result<SendableValue, String> {
        let (debit, result) = match self {
            Self::Upload(upload) => {
                heap.release_unwritten_upload(upload.unread);
                return upload.result.deliver(heap, builtin);
            }
            Self::Ok { value, io_bytes } => (heap.charge_transferred_bytes(io_bytes), Ok(value)),
            Self::Estimated { value, io_bytes } => (heap.charge_io_bytes(io_bytes), Ok(value)),
            Self::ReadErr { message, io_bytes } => {
                // The old resume path reported the read error if its diagnostic
                // fit. Preserve that choice, but debit the actual transfer once.
                if let Err(e) = heap.charge_transferred_bytes(io_bytes)
                    && e.limit_bytes.saturating_sub(e.used_bytes) < message.len() as u64
                {
                    return Err(e.to_string());
                }
                return Err(message);
            }
            Self::CountedErr { message, io_bytes } => {
                (heap.charge_transferred_bytes(io_bytes), Err(message))
            }
            // Legacy unmeasured backend failures use the diagnostic size only on resume.
            Self::Err(message) if builtin.is_none() => {
                (heap.charge_io_bytes(message.len() as u64), Err(message))
            }
            Self::Err(message) => return Err(message),
        };
        debit.map_err(|e| match builtin {
            Some(name) => format!("{name}: {e}"),
            None => e.to_string(),
        })?;
        result
    }
}

fn timer_result(result: Result<(), hiko_builtin_meta::TimeError>) -> IoResult {
    IoResult::Ok {
        value: crate::outcome::encode(result.map(|()| SendableValue::Unit)),
        io_bytes: 0,
    }
}

fn timer_range_error() -> hiko_builtin_meta::TimeError {
    hiko_builtin_meta::TimeError::Timer(hiko_builtin_meta::TimeIoKind::InvalidInput)
}

pub(crate) fn blocking_sleep(duration: Duration) -> Result<(), hiko_builtin_meta::TimeError> {
    Instant::now()
        .checked_add(duration)
        .ok_or_else(timer_range_error)?;
    std::thread::sleep(duration);
    Ok(())
}

impl From<Result<(SendableValue, u64), String>> for IoResult {
    fn from(result: Result<(SendableValue, u64), String>) -> Self {
        match result {
            Ok((value, io_bytes)) => IoResult::Ok { value, io_bytes },
            Err(message) => IoResult::Err(message),
        }
    }
}

/// Abstract I/O backend. Implementations handle the actual I/O
/// (epoll, io_uring, mock, etc.) without the runtime knowing details.
/// Who issued an I/O request, so a backend can share its threads fairly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IoContext {
    /// The process tree (its root pid) the request belongs to.
    pub owner: u64,
    /// Maximum requests of this owner that may run at once.
    pub max_in_flight: usize,
}

impl Default for IoContext {
    fn default() -> Self {
        Self {
            owner: 0,
            max_in_flight: usize::MAX,
        }
    }
}

pub trait IoBackend: Send + Sync {
    /// Register an I/O request. An accepted request must eventually produce a
    /// result unless cancelled. These rules also apply to [Self::register_for].
    ///
    /// Before dropping a rejected or cancelled request known not to have
    /// started, call [IoRequest::cancel_before_dispatch]. Never assume that
    /// removing a waiter means an upload sent no bytes.
    ///
    /// If you exclusively own a timed-out, undispatched upload and must
    /// return a result, settle the full body length and return
    /// `receipt.complete(IoResult::CountedErr { message, io_bytes: 0 })`.
    /// A plain `IoResult::Err` would charge the diagnostic as transferred bytes.
    ///
    /// Claim uploads with [UploadReservation::begin_dispatch] before sending.
    /// On refusal, skip transport and complete the receipt with a cancellation
    /// error. After dispatch, call [UploadReservation::settle] with the unread
    /// byte count before reading the response body, even on failure or
    /// cancellation. Count only known unread bytes.
    /// Return [UploadReceipt::complete] with the response or terminal error.
    fn register(&self, token: IoToken, request: IoRequest) -> Result<(), String>;

    /// Register a request on behalf of `context`. Backends that schedule
    /// fairly across process trees override this; the default ignores the
    /// context.
    fn register_for(
        &self,
        token: IoToken,
        request: IoRequest,
        context: IoContext,
    ) -> Result<(), String> {
        let _ = context;
        self.register(token, request)
    }

    /// Poll for completed I/O operations. Returns immediately.
    /// Non-blocking — returns empty vec if nothing is ready.
    fn poll(&self) -> Vec<(IoToken, IoResult)>;

    /// Wait until a completion may be ready, for at most `timeout`. The
    /// runtime calls this between polls, so a backend that can signal
    /// completions resumes the waiting process without a polling delay.
    /// The default sleeps for `timeout`.
    fn wait_for_completions(&self, timeout: Duration) {
        std::thread::sleep(timeout);
    }

    /// Cancel an outstanding request. The runtime calls this when the process
    /// waiting on `token` is cancelled or otherwise stops waiting.
    ///
    /// Best effort: a backend should release resources held for the request
    /// (for example a pending timer) and may drop its result. A completion
    /// that is still reported for a cancelled token is ignored by the runtime.
    /// Cancelling an unknown or already completed token is a no-op.
    /// Follow [Self::register] for queued requests and upload settlement.
    /// A backend executing `Exec` must additionally prevent queued start or
    /// call `ExecJob::cancel` and wait for child/reader cleanup before returning.
    fn cancel(&self, _token: IoToken) {}
}

/// Mock I/O backend for deterministic testing.
/// Completes requests immediately or after a configurable delay.
pub struct MockIoBackend {
    completed: Mutex<Vec<(IoToken, IoResult)>>,
}

impl Default for MockIoBackend {
    fn default() -> Self {
        Self {
            completed: Mutex::new(Vec::new()),
        }
    }
}

impl MockIoBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

impl IoBackend for MockIoBackend {
    fn register(&self, token: IoToken, request: IoRequest) -> Result<(), String> {
        // Mock: complete immediately with canned responses
        let result = match request {
            IoRequest::Sleep(_) => timer_result(Ok(())),
            IoRequest::HttpGet { url, .. } => mock_http(
                format!("mock response from {url}"),
                HttpResponseFormat::Text,
            ),
            IoRequest::Http {
                url,
                method,
                format,
                reservation,
                ..
            } => {
                if let Some(reservation) = reservation {
                    if reservation.begin_dispatch().is_err() {
                        return Err("http: upload cancelled".into());
                    }
                    reservation.settle(0);
                }
                mock_http(format!("mock {method} {url}"), format)
            }
            IoRequest::ReadFile { path, .. } => mock_read_text(&path),
            #[cfg(feature = "builtin-filesystem")]
            IoRequest::CapReadFile { path, .. } => mock_read_text(&path),
            IoRequest::Extension(job) => extension_result(&job),
            IoRequest::Exec(_) => IoResult::Ok {
                value: crate::outcome::encode::<hiko_builtin_meta::ExecError>(Ok(
                    SendableValue::Tuple(vec![
                        crate::outcome::data(hiko_builtin_meta::ExecStatus::Exited(0)),
                        SendableValue::String("".into()),
                        SendableValue::String("".into()),
                    ]),
                )),
                io_bytes: 0,
            },
        };
        self.completed.lock().unwrap().push((token, result));
        Ok(())
    }

    fn poll(&self) -> Vec<(IoToken, IoResult)> {
        let mut completed = self.completed.lock().unwrap();
        std::mem::take(&mut *completed)
    }
}

/// Upper bound on worker threads, however many requests are in flight.
pub const DEFAULT_MAX_IO_THREADS: usize = 256;

/// How long a worker above the core count waits for work before exiting.
const IDLE_WORKER_EXIT: Duration = Duration::from_secs(5);

/// I/O backend with a shared work queue, an elastic worker pool, and one
/// timer thread.
///
/// Blocking requests wait in one queue per owner (process tree). Idle workers
/// take the next request round-robin across owners, skipping owners that
/// already run their `max_in_flight` requests. When a request arrives and no
/// worker is idle, the pool grows, up to `max_threads`; workers above the core
/// count exit after idling. A slow request therefore occupies only its own
/// worker and never delays unrelated requests.
///
/// An HTTP or exec deadline runs from registration, not from when a worker
/// starts it: the timer thread fails a request that is still queued when its
/// deadline passes, and a worker starting a request shortens its timeouts to
/// the time left. `Sleep` requests never occupy a worker: the timer thread
/// completes them at their deadline.
///
/// Dropping the backend cancels every pending timer and queued request, and
/// waits for running exec jobs to kill/reap their child and join readers.
/// It does not wait for other workers inside a blocking call (an
/// HTTP request, for example). Such a worker exits once its call returns, and
/// its result is discarded. [`ThreadPoolIoBackend::shutdown`] instead joins
/// every worker.
pub struct ThreadPoolIoBackend {
    work: Arc<WorkQueue>,
    completed: Arc<Completions>,
    workers: Mutex<Vec<std::thread::JoinHandle<()>>>,
    timers: Arc<Timers>,
    timer_thread: Option<std::thread::JoinHandle<()>>,
}

/// Results not yet taken by the runtime, and a signal for each new one.
#[derive(Default)]
struct Completions {
    results: Mutex<Vec<(IoToken, IoResult)>>,
    ready: std::sync::Condvar,
}

impl Completions {
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<(IoToken, IoResult)>> {
        self.results.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn push(&self, token: IoToken, result: IoResult) {
        self.lock().push((token, result));
        self.ready.notify_one();
    }

    fn take(&self) -> Vec<(IoToken, IoResult)> {
        std::mem::take(&mut *self.lock())
    }

    fn wait(&self, timeout: Duration) {
        let results = self.lock();
        if results.is_empty() {
            let _ = self.ready.wait_timeout(results, timeout);
        }
    }
}

/// A blocking request waiting for, or running on, a worker.
struct Job {
    token: IoToken,
    request: IoRequest,
    context: IoContext,
    /// When the request must have completed, counted from registration.
    deadline: Option<Instant>,
}

/// Blocking requests not yet started, plus the bookkeeping that decides which
/// one a free worker takes next.
struct WorkQueue {
    state: Mutex<WorkState>,
    available: std::sync::Condvar,
    core_threads: usize,
    max_threads: usize,
}

#[derive(Default)]
struct WorkState {
    /// Queued and running exec jobs, for cancellation without a queue lock.
    execs: std::collections::HashMap<IoToken, crate::vm::ExecJob>,
    /// Queued jobs per owner. An owner is present only while it has jobs.
    queues: std::collections::HashMap<u64, std::collections::VecDeque<Job>>,
    /// Owners with queued jobs, in round-robin order.
    order: std::collections::VecDeque<u64>,
    /// Running jobs per owner. An owner is present only while it has some.
    in_flight: std::collections::HashMap<u64, usize>,
    /// Workers waiting for a job.
    idle: usize,
    /// Live workers.
    threads: usize,
    shutdown: bool,
}

impl WorkState {
    /// Take the next job round-robin across owners, skipping owners at their
    /// in-flight limit.
    fn take_next(&mut self) -> Option<Job> {
        for _ in 0..self.order.len() {
            let owner = self.order.pop_front()?;
            let running = self.in_flight.get(&owner).copied().unwrap_or(0);
            let queue = self.queues.get_mut(&owner)?;
            let limit = queue.front().map_or(0, |job| job.context.max_in_flight);
            if running < limit {
                let job = queue.pop_front()?;
                if queue.is_empty() {
                    self.queues.remove(&owner);
                } else {
                    self.order.push_back(owner);
                }
                *self.in_flight.entry(owner).or_default() += 1;
                return Some(job);
            }
            self.order.push_back(owner);
        }
        None
    }

    /// Queued jobs that could start now: per owner, up to its free slots.
    fn runnable_jobs(&self) -> usize {
        self.queues
            .iter()
            .map(|(owner, queue)| {
                let running = self.in_flight.get(owner).copied().unwrap_or(0);
                let limit = queue.front().map_or(0, |job| job.context.max_in_flight);
                queue.len().min(limit.saturating_sub(running))
            })
            .sum()
    }

    fn finish(&mut self, owner: u64) {
        if let Some(running) = self.in_flight.get_mut(&owner) {
            *running -= 1;
            if *running == 0 {
                self.in_flight.remove(&owner);
            }
        }
    }

    /// Remove a queued job. Returns `None` if it already started or is unknown.
    fn remove_queued(&mut self, token: IoToken) -> Option<Job> {
        let (owner, index) = self.queues.iter().find_map(|(owner, queue)| {
            queue
                .iter()
                .position(|job| job.token == token)
                .map(|index| (*owner, index))
        })?;
        let queue = self.queues.get_mut(&owner)?;
        let job = queue.remove(index);
        if queue.is_empty() {
            self.queues.remove(&owner);
            self.order.retain(|queued| *queued != owner);
        }
        self.execs.remove(&token);
        job
    }
}

impl WorkQueue {
    fn new(core_threads: usize, max_threads: usize) -> Self {
        Self {
            state: Mutex::new(WorkState::default()),
            available: std::sync::Condvar::new(),
            core_threads,
            max_threads,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, WorkState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Queue a job. Returns whether the caller should start another worker.
    fn push(&self, job: Job) -> Result<bool, String> {
        let mut state = self.lock();
        if state.shutdown {
            return Err("io backend is shut down".into());
        }
        if let IoRequest::Exec(exec) = &job.request {
            state.execs.insert(job.token, exec.clone());
        }
        let owner = job.context.owner;
        let queue = state.queues.entry(owner).or_default();
        queue.push_back(job);
        if queue.len() == 1 {
            state.order.push_back(owner);
        }
        // An idle worker woken for an earlier job still counts as idle until
        // it takes that job, so compare against all runnable queued jobs
        // rather than checking for zero idle workers.
        let grow = state.runnable_jobs() > state.idle && state.threads < self.max_threads;
        if grow {
            state.threads += 1;
        }
        self.available.notify_one();
        Ok(grow)
    }

    fn remove_queued(&self, token: IoToken) -> Option<Job> {
        self.lock().remove_queued(token)
    }

    fn cancel(&self, token: IoToken) -> (Option<crate::vm::ExecJob>, Option<Job>) {
        let mut state = self.lock();
        // Running jobs stay discoverable until the worker finishes cleanup,
        // so concurrent cancellers share the same completion barrier.
        let exec = state.execs.get(&token).cloned();
        (exec, state.remove_queued(token))
    }

    /// Drop every queued job and tell workers to exit.
    fn shutdown(&self) {
        let mut state = self.lock();
        state.shutdown = true;
        let execs: Vec<_> = state.execs.drain().map(|(_, exec)| exec).collect();
        let queues = std::mem::take(&mut state.queues);
        state.order.clear();
        self.available.notify_all();
        drop(state);
        for job in queues.into_values().flatten() {
            job.request.cancel_before_dispatch();
        }
        for exec in execs {
            exec.cancel();
        }
    }

    /// Worker thread body.
    fn run_worker(&self, timers: &Timers, completed: &Completions) {
        let mut state = self.lock();
        loop {
            if state.shutdown {
                state.threads -= 1;
                return;
            }
            if let Some(job) = state.take_next() {
                drop(state);
                // The job left the queue, so its queue deadline is moot.
                timers.cancel(job.token);
                let (token, owner) = (job.token, job.context.owner);
                let result = run_job(job);
                completed.push(token, result);
                state = self.lock();
                state.execs.remove(&token);
                state.finish(owner);
                continue;
            }
            state.idle += 1;
            let (next, wait) = self
                .available
                .wait_timeout(state, IDLE_WORKER_EXIT)
                .unwrap_or_else(|e| e.into_inner());
            state = next;
            state.idle -= 1;
            if wait.timed_out() && state.threads > self.core_threads && state.order.is_empty() {
                state.threads -= 1;
                return;
            }
        }
    }
}

/// When an HTTP or exec request must have completed, counted from `issued`.
fn request_deadline(request: &IoRequest, issued: Instant) -> Option<Instant> {
    match request {
        IoRequest::HttpGet { timeouts, .. } | IoRequest::Http { timeouts, .. } => {
            issued.checked_add(timeouts.global)
        }
        IoRequest::Exec(exec) => issued.checked_add(exec.timeout()),
        _ => None,
    }
}

fn queued_timeout_error(request: &IoRequest) -> IoResult {
    if let IoRequest::Exec(exec) = request {
        // Queue expiry owns the removed job, so no execution has started.
        exec.cancel();
        return IoResult::Err(exec.timeout_error());
    }
    let builtin = match request {
        IoRequest::Http { format, .. } => format.builtin_name(),
        _ => "http_get",
    };
    let message = format!("{builtin}: http: timeout: deadline passed while the request was queued");
    if let Some(upload) = request.upload() {
        return upload.undispatched().complete(IoResult::CountedErr {
            message,
            io_bytes: 0,
        });
    }
    IoResult::Err(message)
}

/// A request dequeued with less time than this before its deadline fails
/// instead of starting. It could not complete anyway, and ureq does not
/// honour timeouts of about one millisecond: they take about a second.
const MIN_START_BUDGET: Duration = Duration::from_millis(10);

/// Run a dequeued job, shortening HTTP timeouts to the time left before its
/// deadline.
fn run_job(mut job: Job) -> IoResult {
    if let Some(deadline) = job.deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        if left < MIN_START_BUDGET && !matches!(job.request, IoRequest::Exec(_)) {
            return queued_timeout_error(&job.request);
        }
        if let IoRequest::HttpGet { timeouts, .. } | IoRequest::Http { timeouts, .. } =
            &mut job.request
        {
            timeouts.global = timeouts.global.min(left);
            timeouts.connect = timeouts.connect.min(left);
        }
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match job.request {
        IoRequest::Exec(exec) => exec_result(&exec, job.deadline),
        request => execute_io_request(request),
    }))
    .unwrap_or_else(|_| IoResult::Err("io backend worker panicked".into()))
}

/// Pending timers, shared by the backend and its timer thread: `Sleep`
/// requests, and deadlines of queued HTTP/exec requests.
struct Timers {
    state: Mutex<TimerState>,
    changed: std::sync::Condvar,
}

#[derive(Default)]
struct TimerState {
    /// Min-heap of deadlines. It may hold entries for cancelled tokens; those
    /// are skipped when they reach the top, and pruned when they dominate.
    deadlines: std::collections::BinaryHeap<std::cmp::Reverse<(Instant, u64)>>,
    /// Tokens whose timer has neither fired nor been cancelled.
    pending: std::collections::HashMap<IoToken, TimerKind>,
    shutdown: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TimerKind {
    /// Complete a `Sleep` request.
    Sleep,
    TimerRangeError,
    /// Fail the request if it is still queued.
    QueueDeadline,
}

impl TimerState {
    fn add_at(&mut self, token: IoToken, deadline: Instant, kind: TimerKind) -> Result<(), String> {
        if self.shutdown {
            return Err("io backend is shut down".into());
        }
        self.deadlines.push(std::cmp::Reverse((deadline, token.0)));
        self.pending.insert(token, kind);
        Ok(())
    }

    fn cancel(&mut self, token: IoToken) -> bool {
        if self.pending.remove(&token).is_none() {
            return false;
        }
        // Keep the heap proportional to the live timers so that cancelled
        // long sleeps and refused publications do not accumulate.
        if self.deadlines.len() > 2 * self.pending.len() + 16 {
            self.deadlines
                .retain(|entry| self.pending.contains_key(&IoToken(entry.0.1)));
        }
        true
    }
}

impl Timers {
    fn new() -> Self {
        Self {
            state: Mutex::new(TimerState::default()),
            changed: std::sync::Condvar::new(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, TimerState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn add(&self, token: IoToken, duration: Duration) -> Result<(), String> {
        let now = Instant::now();
        match now.checked_add(duration) {
            Some(deadline) => self.add_at(token, deadline, TimerKind::Sleep),
            None => self.add_at(token, now, TimerKind::TimerRangeError),
        }
    }

    fn add_at(&self, token: IoToken, deadline: Instant, kind: TimerKind) -> Result<(), String> {
        let mut state = self.lock();
        state.add_at(token, deadline, kind)?;
        self.changed.notify_one();
        Ok(())
    }

    /// Keep cancellation/expiry out until the deadline and job are both
    /// published. The callback takes the work lock: order is timers -> work.
    fn publish_queued(
        &self,
        token: IoToken,
        deadline: Instant,
        publish: impl FnOnce() -> Result<bool, String>,
    ) -> Result<bool, String> {
        let mut state = self.lock();
        state.add_at(token, deadline, TimerKind::QueueDeadline)?;
        let result = publish();
        if result.is_err() {
            state.cancel(token);
        }
        self.changed.notify_one();
        result
    }

    fn cancel(&self, token: IoToken) {
        self.cancel_queued(token, || {});
    }

    /// Exclude publication until both timer cleanup and queue removal finish,
    /// even when the token was unknown at the start of cancellation.
    fn cancel_queued(&self, token: IoToken, remove: impl FnOnce()) {
        let mut state = self.lock();
        if state.cancel(token) {
            self.changed.notify_one();
        }
        remove();
    }

    fn shutdown(&self) {
        let mut state = self.lock();
        state.shutdown = true;
        state.pending.clear();
        state.deadlines.clear();
        self.changed.notify_all();
    }

    /// Timer thread body: complete each pending sleep at its deadline, and
    /// fail each HTTP/exec request still queued at its deadline.
    ///
    /// Lock order is timers, then work queue; nothing takes them the other way.
    fn run(&self, completed: &Completions, work: &WorkQueue) {
        let mut state = self.lock();
        loop {
            if state.shutdown {
                return;
            }
            let now = Instant::now();
            match state.deadlines.peek().map(|entry| entry.0) {
                None => {
                    state = self.changed.wait(state).unwrap_or_else(|e| e.into_inner());
                }
                Some((deadline, raw_token)) if deadline <= now => {
                    state.deadlines.pop();
                    let token = IoToken(raw_token);
                    match state.pending.remove(&token) {
                        Some(TimerKind::Sleep) => completed.push(token, timer_result(Ok(()))),
                        Some(TimerKind::TimerRangeError) => {
                            completed.push(token, timer_result(Err(timer_range_error())))
                        }
                        Some(TimerKind::QueueDeadline) => {
                            if let Some(job) = work.remove_queued(token) {
                                completed.push(token, queued_timeout_error(&job.request));
                            }
                        }
                        None => {}
                    }
                }
                Some((deadline, _)) => {
                    state = self
                        .changed
                        .wait_timeout(state, deadline - now)
                        .unwrap_or_else(|e| e.into_inner())
                        .0;
                }
            }
        }
    }
}

impl ThreadPoolIoBackend {
    /// A pool that keeps `num_threads` workers and grows up to
    /// [`DEFAULT_MAX_IO_THREADS`] while requests are waiting.
    pub fn new(num_threads: usize) -> Self {
        Self::with_max_threads(num_threads, DEFAULT_MAX_IO_THREADS)
    }

    /// A pool that keeps `core_threads` workers and grows up to `max_threads`.
    pub fn with_max_threads(core_threads: usize, max_threads: usize) -> Self {
        let core_threads = core_threads.max(1);
        let max_threads = max_threads.max(core_threads);
        let completed = Arc::new(Completions::default());
        let work = Arc::new(WorkQueue::new(core_threads, max_threads));
        let timers = Arc::new(Timers::new());
        let timer_thread = {
            let timers = Arc::clone(&timers);
            let done = Arc::clone(&completed);
            let work = Arc::clone(&work);
            std::thread::spawn(move || timers.run(&done, &work))
        };

        let backend = Self {
            work,
            completed,
            workers: Mutex::new(Vec::with_capacity(core_threads)),
            timers,
            timer_thread: Some(timer_thread),
        };
        backend.work.lock().threads = core_threads;
        for _ in 0..core_threads {
            backend.spawn_worker();
        }
        backend
    }

    fn spawn_worker(&self) {
        let work = Arc::clone(&self.work);
        let timers = Arc::clone(&self.timers);
        let done = Arc::clone(&self.completed);
        let worker = std::thread::spawn(move || work.run_worker(&timers, &done));
        let mut workers = self.workers.lock().unwrap_or_else(|e| e.into_inner());
        workers.retain(|handle| !handle.is_finished());
        workers.push(worker);
    }

    /// Live worker threads.
    pub fn worker_count(&self) -> usize {
        self.work.lock().threads
    }

    /// Stop accepting requests, cancel pending timers, and join every thread.
    ///
    /// This blocks until in-flight blocking requests (HTTP, file reads)
    /// return. Dropping the backend does not wait for those.
    pub fn shutdown(&mut self) -> Result<(), String> {
        self.stop_timers();
        self.work.shutdown();
        let workers = self.workers.get_mut().unwrap_or_else(|e| e.into_inner());
        let mut panicked = 0;
        for worker in workers.drain(..) {
            if worker.join().is_err() {
                panicked += 1;
            }
        }
        if panicked == 0 {
            Ok(())
        } else {
            Err(format!("{panicked} io backend worker(s) panicked"))
        }
    }

    /// Cancel every pending timer and join the timer thread. This is prompt:
    /// the timer thread only ever blocks on its own condition variable.
    fn stop_timers(&mut self) {
        self.timers.shutdown();
        if let Some(timer_thread) = self.timer_thread.take() {
            let _ = timer_thread.join();
        }
    }
}

impl IoBackend for ThreadPoolIoBackend {
    fn register(&self, token: IoToken, request: IoRequest) -> Result<(), String> {
        self.register_for(token, request, IoContext::default())
    }

    fn register_for(
        &self,
        token: IoToken,
        request: IoRequest,
        context: IoContext,
    ) -> Result<(), String> {
        if let IoRequest::Sleep(duration) = request {
            return self.timers.add(token, duration);
        }
        let deadline = request_deadline(&request, Instant::now());
        let upload = request.upload().cloned();
        let extension = request.extension_job();
        let job = Job {
            token,
            request,
            context,
            deadline,
        };
        let grow = match deadline {
            Some(deadline) => self
                .timers
                .publish_queued(token, deadline, || self.work.push(job)),
            None => self.work.push(job),
        }
        .inspect_err(|_| {
            // Only this backend knows that failed publication means no
            // dispatch. A custom backend may have already sent the body.
            if let Some(upload) = upload {
                upload.undispatched();
            }
            // Publication locks are released before dropping native captures.
            if let Some(job) = extension {
                job.cancel_before_dispatch();
            }
        })?;
        if grow {
            self.spawn_worker();
        }
        Ok(())
    }

    fn poll(&self) -> Vec<(IoToken, IoResult)> {
        self.completed.take()
    }

    fn wait_for_completions(&self, timeout: Duration) {
        self.completed.wait(timeout);
    }

    fn cancel(&self, token: IoToken) {
        // Queued requests are dropped. Running exec jobs are interrupted and
        // cleaned up; other blocking calls finish normally and the runtime
        // ignores their late results.
        let (mut exec, mut removed) = (None, None);
        self.timers.cancel_queued(token, || {
            (exec, removed) = self.work.cancel(token);
        });
        // Neither dropping native captures nor waiting for exec cleanup
        // may hold the timer or queue locks.
        if let Some(job) = removed {
            job.request.cancel_before_dispatch();
        }
        if let Some(exec) = exec {
            exec.cancel();
        }
    }
}

impl Drop for ThreadPoolIoBackend {
    fn drop(&mut self) {
        self.stop_timers();
        // Idle workers exit. Workers inside a blocking call are detached
        // rather than joined, so dropping the backend never waits on the
        // network or the disk.
        self.work.shutdown();
        self.workers
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

/// GitHub charges completed pipe reads directly. Other jobs estimate delivered bytes.
fn extension_result(job: &crate::extension::ExtensionJob) -> IoResult {
    match job.run() {
        Ok(value) => IoResult::Estimated {
            io_bytes: job.estimated_io(&value),
            value,
        },
        // Provider transfers are already metered by JobContext. As inline,
        // never charge the terminal diagnostic or mask it at the byte cap.
        Err(message) if crate::extension::provider::signature(&job.builtin).is_some() => {
            IoResult::CountedErr {
                message,
                io_bytes: 0,
            }
        }
        Err(message) => IoResult::Err(message),
    }
}

fn exec_result(job: &crate::vm::ExecJob, deadline: Option<Instant>) -> IoResult {
    let result = match deadline {
        Some(deadline) => job.run_until(deadline),
        None => job.run(),
    };
    match result {
        Err(message) if job.output_bytes() > 0 => IoResult::CountedErr {
            message,
            io_bytes: job.output_bytes(),
        },
        other => other.into(),
    }
}

fn mock_http(body: String, format: HttpResponseFormat) -> IoResult {
    use SendableValue as S;
    let io_bytes = body.len() as u64;
    let payload = match format {
        HttpResponseFormat::Text => S::String(body.into()),
        HttpResponseFormat::Bytes => S::Bytes(body.into_bytes().into()),
        HttpResponseFormat::Json | HttpResponseFormat::Msgpack => S::Data {
            tag: 0,
            fields: vec![],
        },
    };
    let value = crate::outcome::encode(Ok::<_, hiko_builtin_meta::ClientError>(S::Tuple(vec![
        S::Int(200),
        S::List(vec![]),
        payload,
    ])));
    IoResult::Ok { value, io_bytes }
}

pub(crate) fn execute_io_request(request: IoRequest) -> IoResult {
    match request {
        IoRequest::Exec(job) => exec_result(&job, None),
        IoRequest::Extension(job) => extension_result(&job),
        IoRequest::Sleep(duration) => timer_result(blocking_sleep(duration)),
        IoRequest::HttpGet {
            url,
            max_response,
            timeouts,
        } => aio_http_get(&url, max_response, timeouts).unwrap_or_else(IoResult::Err),
        IoRequest::Http {
            method,
            url,
            headers,
            body,
            reservation,
            format,
            max_response,
            timeouts,
        } => aio_http(
            format.builtin_name(),
            &method,
            &url,
            &headers,
            &body,
            reservation.as_deref(),
            format,
            max_response,
            timeouts,
        )
        .unwrap_or_else(IoResult::Err),
        IoRequest::ReadFile { path, max_bytes } => read_text_file(&path, max_bytes).into(),
        #[cfg(feature = "builtin-filesystem")]
        IoRequest::CapReadFile {
            candidates,
            preopen_error,
            max_bytes,
            ..
        } => read_text_in(&candidates, preopen_error, max_bytes).into(),
    }
}

impl From<TextRead> for IoResult {
    fn from(read: TextRead) -> Self {
        match read {
            Ok(text) => Ok(encode_text(text)).into(),
            Err(ReadFailure {
                message,
                io_bytes: 0,
            }) => Self::Err(message),
            Err(ReadFailure { message, io_bytes }) => Self::ReadErr { message, io_bytes },
        }
    }
}

fn mock_read_text(path: &str) -> IoResult {
    let text = format!("mock contents of {path}");
    let io_bytes = text.len() as u64;
    Ok(encode_text((Ok(text), io_bytes))).into()
}

fn encode_text((text, io_bytes): (Result<String, FilesystemError>, u64)) -> (SendableValue, u64) {
    let text = text.map(|text| SendableValue::String(text.into()));
    (crate::outcome::encode(text), io_bytes)
}

/// Async HTTP GET — runs on I/O pool thread.
#[cfg(feature = "builtin-http")]
fn aio_http_get(
    url: &HttpUri,
    max_response: ReadLimit,
    timeouts: HttpTimeouts,
) -> Result<IoResult, String> {
    aio_http(
        "http_get",
        "GET",
        url,
        &[],
        "",
        None,
        HttpResponseFormat::Text,
        max_response,
        timeouts,
    )
}

#[cfg(feature = "builtin-http")]
#[allow(clippy::too_many_arguments)]
fn aio_http(
    builtin: &str,
    method: &str,
    url: &HttpUri,
    req_headers: &[(String, String)],
    body: &str,
    reservation: Option<&UploadReservation>,
    format: HttpResponseFormat,
    max_response: ReadLimit,
    timeouts: HttpTimeouts,
) -> Result<IoResult, String> {
    use crate::outcome::encode;
    if let Some(reservation) = reservation
        && let Err(receipt) = reservation.begin_dispatch()
    {
        return Ok(receipt.complete(IoResult::CountedErr {
            message: format!("{builtin}: upload cancelled"),
            io_bytes: 0,
        }));
    }
    let mut unread = body.as_bytes();
    let response = http::dispatch(method, url, req_headers, &mut unread, timeouts);
    // An early final response (Expect: 100-continue) can leave the entire
    // body unread. Release it before bounding the response, not at resume.
    let (receipt, max_response) = if let Some(reservation) = reservation {
        let (receipt, remaining) = reservation.settle_for_response(unread.len() as u64);
        (
            Some(receipt),
            ReadLimit::new(max_response.max_bytes, max_response.limit_name, remaining),
        )
    } else {
        (None, max_response)
    };
    let result = match response {
        Ok(response) => Ok(finish_response(builtin, format, max_response, response)),
        Err(error) => http::transport(builtin, error).map(|cause| IoResult::Ok {
            value: encode(Err(cause)),
            io_bytes: 0,
        }),
    };
    match receipt {
        Some(receipt) if !unread.is_empty() => Ok(receipt.complete(result.unwrap_or_else(
            |message| IoResult::CountedErr {
                message,
                io_bytes: 0,
            },
        ))),
        _ => result,
    }
}

#[cfg(feature = "builtin-http")]
fn finish_response(
    builtin: &str,
    format: HttpResponseFormat,
    max_response: ReadLimit,
    response: hiko_common::ClientResponse,
) -> IoResult {
    use crate::outcome::encode;
    use SendableValue as S;
    let (outcome, io_bytes) = match http::finish(builtin, format, max_response, response) {
        Ok(result) => result,
        Err(ReadFailure { message, io_bytes }) => {
            return IoResult::CountedErr { message, io_bytes };
        }
    };
    let value = match outcome {
        Err(cause) => encode(Err(cause)),
        Ok((parts, body)) => {
            let body = match body {
                http::Body::Bytes(bytes) => S::Bytes(bytes.into()),
                http::Body::Text(text) => S::String(text.into()),
                http::Body::Json(value) => match json_value_to_sendable(&value) {
                    Ok(value) => value,
                    Err(message) => return IoResult::CountedErr { message, io_bytes },
                },
            };
            let status = S::Int(i64::from(parts.status.as_u16()));
            let headers = S::List(
                parts
                    .headers
                    .iter()
                    .map(|(name, value)| {
                        S::Tuple(vec![
                            S::String(name.as_str().into()),
                            S::Bytes(value.as_bytes().into()),
                        ])
                    })
                    .collect(),
            );
            encode::<hiko_builtin_meta::ClientError>(Ok(S::Tuple(vec![status, headers, body])))
        }
    };
    IoResult::Ok { value, io_bytes }
}

#[cfg(not(feature = "builtin-http"))]
fn aio_http_get(
    url: &str,
    max_response: ReadLimit,
    timeouts: HttpTimeouts,
) -> Result<IoResult, String> {
    let _ = (url, max_response, timeouts);
    Err("http_get is not available in this build".into())
}

#[cfg(not(feature = "builtin-http"))]
#[allow(clippy::too_many_arguments)]
fn aio_http(
    builtin: &str,
    method: &str,
    url: &str,
    req_headers: &[(String, String)],
    body: &str,
    _reservation: Option<&UploadReservation>,
    format: HttpResponseFormat,
    max_response: ReadLimit,
    timeouts: HttpTimeouts,
) -> Result<IoResult, String> {
    let _ = (
        builtin,
        method,
        url,
        req_headers,
        body,
        format,
        max_response,
        timeouts,
    );
    Err("HTTP builtins are not available in this build".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "builtin-filesystem")]
    #[test]
    fn a_refusal_stops_before_a_later_folder_is_tried() {
        use std::io::{Error, ErrorKind};
        let dir = || {
            std::sync::Arc::new(
                cap_std::fs::Dir::open_ambient_dir(".", cap_std::ambient_authority()).unwrap(),
            )
        };
        let candidates: Vec<_> = ["first", "second", "third"]
            .into_iter()
            .map(|name| CapFsCandidate {
                root: name.into(),
                dir: dir(),
                relative_path: name.into(),
            })
            .collect();
        let run = |first: ErrorKind, second: ErrorKind| {
            let tried = std::cell::RefCell::new(Vec::new());
            let result = open_beneath("read_file", &candidates, None, |_, path| {
                tried.borrow_mut().push(path.to_owned());
                match path.to_str() {
                    Some("first") => Err(Error::from(first)),
                    Some("second") => Err(Error::from(second)),
                    _ => Ok(()),
                }
            });
            (result, tried.into_inner().len())
        };
        // Misses move on, and the first folder that opens decides.
        let (result, tried) = run(ErrorKind::NotFound, ErrorKind::NotFound);
        assert_eq!((result, tried), (Ok(Ok(())), 3));
        // A refusal stops at once, even though "third" would open.
        for (first, second, at) in [
            (ErrorKind::PermissionDenied, ErrorKind::NotFound, 1),
            (ErrorKind::NotFound, ErrorKind::PermissionDenied, 2),
            (ErrorKind::NotFound, ErrorKind::Other, 2),
        ] {
            let (result, tried) = run(first, second);
            assert!(result.is_err(), "{first:?} {second:?}: {result:?}");
            assert_eq!(tried, at, "{first:?} {second:?}");
        }
        assert!(open_beneath("read_file", &[], None, |_, _| Ok(())).is_err());
    }

    #[test]
    fn file_limit_diagnostic_survives_competing_shared_debit() {
        let mut heap = crate::heap::Heap::new();
        heap.set_max_io_bytes(1025);
        let limit = ReadLimit::new(1024, "max_file_read_bytes", heap.remaining_io_bytes());
        let completion = IoResult::from(read_text_from(&[0; 1025][..], limit));
        heap.io_budget().unwrap().try_charge(1).unwrap();
        assert_eq!(
            completion.deliver(&mut heap, None).unwrap_err(),
            limit.exceeded_message("read_file")
        );
        assert_eq!(heap.remaining_io_bytes(), Some(0));
    }

    #[test]
    fn timer_range_refusal_is_an_accounted_outcome_not_a_clamped_sleep() {
        let backend = ThreadPoolIoBackend::new(1);
        backend
            .register(IoToken(1), IoRequest::Sleep(Duration::MAX))
            .unwrap();
        backend.wait_for_completions(Duration::from_secs(5));
        let results = backend.poll();
        let [(IoToken(1), IoResult::Ok { value, io_bytes: 0 })] = results.as_slice() else {
            panic!("expected one completion");
        };
        assert!(matches!(
            value,
            SendableValue::Data {
                tag: hiko_builtin_meta::RESULT_ERR_TAG,
                ..
            }
        ));
        let shape = crate::shape_check::parse_return_type(
            hiko_builtin_meta::builtin_type_signature("sleep")
                .unwrap()
                .ty,
        )
        .unwrap()
        .shape;
        crate::shape_check::check_shape(value, &shape).unwrap();
    }

    #[test]
    fn test_mock_sleep_completes_immediately() {
        let backend = MockIoBackend::new();
        backend
            .register(IoToken(1), IoRequest::Sleep(Duration::from_millis(100)))
            .unwrap();
        let results = backend.poll();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].0, IoToken(1));
        assert!(matches!(
            results[0].1,
            IoResult::Ok {
                value: SendableValue::Data {
                    tag: hiko_builtin_meta::RESULT_OK_TAG,
                    ..
                },
                io_bytes: 0
            }
        ));
    }

    #[test]
    fn test_mock_poll_drains() {
        let backend = MockIoBackend::new();
        backend
            .register(IoToken(1), IoRequest::Sleep(Duration::from_millis(0)))
            .unwrap();
        let r1 = backend.poll();
        assert_eq!(r1.len(), 1);
        let r2 = backend.poll();
        assert_eq!(r2.len(), 0);
    }

    #[test]
    fn test_thread_pool_zero_threads_still_accepts_request() {
        let backend = ThreadPoolIoBackend::new(0);
        backend
            .register(IoToken(1), IoRequest::Sleep(Duration::from_millis(0)))
            .unwrap();

        for _ in 0..50 {
            let results = backend.poll();
            if !results.is_empty() {
                assert_eq!(results.len(), 1);
                assert_eq!(results[0].0, IoToken(1));
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }

        panic!("thread pool backend did not complete request");
    }

    #[test]
    fn test_thread_pool_sleep_does_not_occupy_a_worker() {
        // One worker: a long sleep must not delay a request queued behind it.
        let backend = ThreadPoolIoBackend::new(1);
        backend
            .register(IoToken(1), IoRequest::Sleep(Duration::from_secs(60)))
            .unwrap();
        backend
            .register(IoToken(2), IoRequest::Sleep(Duration::from_millis(0)))
            .unwrap();
        loop {
            let results = backend.poll();
            if let Some((token, _)) = results.first() {
                assert_eq!(*token, IoToken(2));
                break;
            }
            std::thread::yield_now();
        }
        assert!(backend.timers.lock().pending.contains_key(&IoToken(1)));
    }

    #[test]
    fn test_thread_pool_wait_returns_when_a_request_completes() {
        let backend = ThreadPoolIoBackend::new(1);
        backend
            .register(IoToken(1), IoRequest::Sleep(Duration::from_millis(10)))
            .unwrap();
        let start = std::time::Instant::now();
        // Returns on the completion, not at the end of the timeout.
        while backend.completed.lock().is_empty() {
            backend.wait_for_completions(Duration::from_secs(30));
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "wait took {:?}",
            start.elapsed()
        );
        assert_eq!(backend.poll()[0].0, IoToken(1));
    }

    #[test]
    fn test_thread_pool_wait_returns_at_once_when_a_result_is_ready() {
        let backend = ThreadPoolIoBackend::new(1);
        backend.completed.push(
            IoToken(1),
            IoResult::Ok {
                value: SendableValue::Unit,
                io_bytes: 0,
            },
        );
        let start = std::time::Instant::now();
        backend.wait_for_completions(Duration::from_secs(30));
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "wait took {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn test_thread_pool_cancel_releases_timer() {
        let backend = ThreadPoolIoBackend::new(1);
        backend
            .register(IoToken(1), IoRequest::Sleep(Duration::from_secs(60)))
            .unwrap();
        backend.cancel(IoToken(1));
        backend.cancel(IoToken(1));
        backend.cancel(IoToken(99));
        assert!(backend.timers.lock().pending.is_empty());
    }

    #[test]
    fn test_thread_pool_drop_with_pending_sleep_is_prompt() {
        let backend = ThreadPoolIoBackend::new(2);
        backend
            .register(IoToken(1), IoRequest::Sleep(Duration::from_secs(60)))
            .unwrap();
        let start = std::time::Instant::now();
        drop(backend);
        assert!(
            start.elapsed() < Duration::from_millis(100),
            "drop took {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn test_thread_pool_shutdown_closes_registration() {
        let mut backend = ThreadPoolIoBackend::new(1);
        backend.shutdown().unwrap();

        let err = backend
            .register(IoToken(1), IoRequest::Sleep(Duration::from_millis(0)))
            .unwrap_err();
        assert!(err.contains("shut down"));
    }

    /// Local HTTP server that answers each request after `delay`, one thread
    /// per connection. Returns its URL and a count of accepted connections.
    #[cfg(feature = "builtin-http")]
    fn slow_server(delay: Duration) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let accepted = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = Arc::clone(&accepted);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                std::thread::spawn(move || {
                    let mut request = [0u8; 1024];
                    let _ = stream.read(&mut request);
                    std::thread::sleep(delay);
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                    );
                });
            }
        });
        (format!("http://{addr}/"), accepted)
    }

    #[cfg(feature = "builtin-http")]
    fn http_get_request(url: &str, timeout: Duration) -> IoRequest {
        IoRequest::HttpGet {
            url: url.parse().unwrap(),
            max_response: ReadLimit {
                max_bytes: 1024,
                limit_name: "max_http_response_bytes",
            },
            timeouts: HttpTimeouts {
                connect: timeout,
                global: timeout,
            },
        }
    }

    /// An isolated publication transaction: actors below drive the queue and
    /// timer thread explicitly, so worker scheduling cannot choose the race.
    #[cfg(feature = "builtin-http")]
    fn publication_backend() -> ThreadPoolIoBackend {
        let backend = ThreadPoolIoBackend {
            work: Arc::new(WorkQueue::new(1, 1)),
            completed: Arc::new(Completions::default()),
            workers: Mutex::new(Vec::new()),
            timers: Arc::new(Timers::new()),
            timer_thread: None,
        };
        // Reserve the worker slot so register_for cannot start a real worker;
        // each test drives handoff/expiry explicitly.
        backend.work.lock().threads = 1;
        backend
    }

    #[cfg(feature = "builtin-http")]
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum PublicationRace {
        Cancel,
        Expire,
        Worker,
    }

    #[cfg(feature = "builtin-http")]
    fn assert_atomic_publication(race: PublicationRace) {
        use std::sync::{TryLockError, mpsc};

        let backend = publication_backend();
        let token = IoToken(1);
        let deadline = Instant::now();
        let mut job = Some(Job {
            token,
            request: http_get_request("http://127.0.0.1:9", Duration::ZERO),
            context: IoContext::default(),
            deadline: Some(deadline),
        });
        let (observed, observation) = mpsc::channel();
        let mut isolated = false;
        std::thread::scope(|scope| {
            let mut actor = None;
            backend
                .timers
                .publish_queued(token, deadline, || {
                    let grow = if race == PublicationRace::Worker {
                        Some(backend.work.push(job.take().unwrap())?)
                    } else {
                        None
                    };
                    actor = Some(scope.spawn(|| {
                        let taken = if race == PublicationRace::Worker {
                            Some(backend.work.lock().take_next().expect("published job"))
                        } else {
                            None
                        };
                        // This probe occurs inside publication, before the
                        // actor's blocking cleanup/expiry. A split publication
                        // lets it observe a half-registered request.
                        let hidden = matches!(
                            backend.timers.state.try_lock(),
                            Err(TryLockError::WouldBlock)
                        );
                        observed.send(hidden).unwrap();
                        match race {
                            PublicationRace::Cancel => backend.cancel(token),
                            PublicationRace::Expire => {
                                backend.timers.run(&backend.completed, &backend.work);
                            }
                            PublicationRace::Worker => {
                                let job = taken.unwrap();
                                backend.timers.cancel(token);
                                let owner = job.context.owner;
                                backend.completed.push(token, run_job(job));
                                backend.work.lock().finish(owner);
                            }
                        }
                    }));
                    isolated = observation.recv_timeout(Duration::from_secs(5)).unwrap();
                    match grow {
                        Some(grow) => Ok(grow),
                        None => backend.work.push(job.take().unwrap()),
                    }
                })
                .unwrap();

            if race != PublicationRace::Expire {
                actor.take().unwrap().join().unwrap();
            } else if isolated {
                let end = Instant::now() + Duration::from_secs(5);
                while backend.completed.lock().is_empty() && Instant::now() < end {
                    backend
                        .completed
                        .wait(end.saturating_duration_since(Instant::now()));
                }
            }
            let pending = backend.timers.lock().pending.len();
            backend.timers.shutdown();
            if let Some(actor) = actor {
                actor.join().unwrap();
            }
            assert!(
                isolated,
                "actor observed timer state during queue publication"
            );
            assert_eq!(pending, 0, "active timer left after cleanup");
            let work = backend.work.lock();
            assert!(work.queues.is_empty());
            assert!(work.order.is_empty());
            assert!(work.in_flight.is_empty());
            let results = backend.poll();
            if race == PublicationRace::Cancel {
                assert!(results.is_empty());
            } else {
                assert_eq!(results.len(), 1);
                assert_eq!(results[0].0, token);
                assert!(matches!(&results[0].1, IoResult::Err(e) if e.contains("timeout")));
            }
        });
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn test_atomic_queue_publication_cancel() {
        assert_atomic_publication(PublicationRace::Cancel);
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn test_atomic_queue_publication_expiry() {
        assert_atomic_publication(PublicationRace::Expire);
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn test_atomic_queue_publication_worker_handoff() {
        assert_atomic_publication(PublicationRace::Worker);
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn test_atomic_queue_publication_cancellation_straddles_registration() {
        use std::sync::{TryLockError, mpsc};

        let backend = publication_backend();
        let token = IoToken(1);
        let (observed, observation) = mpsc::channel();
        std::thread::scope(|scope| {
            let mut registration = None;
            let mut isolated = false;
            backend.timers.cancel_queued(token, || {
                registration = Some(scope.spawn(|| {
                    let hidden = matches!(
                        backend.timers.state.try_lock(),
                        Err(TryLockError::WouldBlock)
                    );
                    if hidden {
                        observed.send(hidden).unwrap();
                    }
                    // If publication is not excluded, finish it before queue
                    // removal: split cancellation would orphan its timer.
                    backend
                        .register(
                            token,
                            http_get_request("http://127.0.0.1:9", Duration::ZERO),
                        )
                        .unwrap();
                    if !hidden {
                        observed.send(hidden).unwrap();
                    }
                }));
                isolated = observation.recv_timeout(Duration::from_secs(5)).unwrap();
                backend.work.remove_queued(token);
            });
            registration.unwrap().join().unwrap();
            let pending = backend.timers.lock().pending.contains_key(&token);
            let queued = !backend.work.lock().queues.is_empty();
            backend.cancel(token);
            assert_eq!(pending, queued, "cancellation left an orphaned deadline");
            assert!(isolated, "registration entered during cancellation cleanup");
            assert!(backend.timers.lock().pending.is_empty());
            assert!(backend.work.lock().queues.is_empty());
            assert!(backend.poll().is_empty());
        });
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn test_atomic_queue_publication_queue_refusal_rolls_back_deadline() {
        let backend = publication_backend();
        backend.work.shutdown();
        let error = backend
            .register(
                IoToken(1),
                http_get_request("http://127.0.0.1:9", Duration::ZERO),
            )
            .unwrap_err();
        assert_eq!(error, "io backend is shut down");
        assert!(backend.timers.lock().pending.is_empty());
        backend.cancel(IoToken(1));
        backend.cancel(IoToken(1));
        assert!(backend.timers.lock().pending.is_empty());
        assert!(backend.work.lock().queues.is_empty());
        assert!(backend.poll().is_empty());
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn test_atomic_queue_publication_timer_shutdown_does_not_publish_job() {
        let backend = publication_backend();
        backend.timers.shutdown();
        let error = backend
            .register(
                IoToken(1),
                http_get_request("http://127.0.0.1:9", Duration::ZERO),
            )
            .unwrap_err();
        assert_eq!(error, "io backend is shut down");
        assert!(backend.work.lock().queues.is_empty());
        assert!(backend.timers.lock().pending.is_empty());
        assert!(backend.poll().is_empty());
    }

    /// Poll until `count` completions arrived or `limit` passed.
    fn collect(
        backend: &ThreadPoolIoBackend,
        count: usize,
        limit: Duration,
    ) -> Vec<(IoToken, IoResult, Duration)> {
        let start = Instant::now();
        let mut results = Vec::new();
        while results.len() < count && start.elapsed() < limit {
            for (token, result) in backend.poll() {
                results.push((token, result, start.elapsed()));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        results
    }

    #[test]
    fn test_thread_pool_sleeps_never_occupy_a_worker() {
        // One worker, which may never grow: if any sleep took the worker, the
        // file read below could not run until that sleep ended.
        let backend = ThreadPoolIoBackend::with_max_threads(1, 1);
        for raw in 0..50 {
            backend
                .register(IoToken(raw), IoRequest::Sleep(Duration::from_secs(60)))
                .unwrap();
        }
        let path = std::env::temp_dir().join(format!("hiko-io-pool-{}", std::process::id()));
        std::fs::write(&path, "data").unwrap();
        backend
            .register(
                IoToken(100),
                IoRequest::ReadFile {
                    path: path.to_string_lossy().into_owned(),
                    max_bytes: ReadLimit {
                        max_bytes: 1024,
                        limit_name: "max_file_read_bytes",
                    },
                },
            )
            .unwrap();
        let results = collect(&backend, 1, Duration::from_secs(1));
        let _ = std::fs::remove_file(path);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].0, IoToken(100));
        assert!(matches!(results[0].1, IoResult::Ok { .. }));
        assert_eq!(backend.worker_count(), 1);
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn test_thread_pool_grows_while_workers_are_busy() {
        let (url, _) = slow_server(Duration::from_millis(500));
        let backend = ThreadPoolIoBackend::with_max_threads(2, 16);
        for raw in 0..6 {
            backend
                .register(IoToken(raw), http_get_request(&url, Duration::from_secs(5)))
                .unwrap();
        }
        let results = collect(&backend, 6, Duration::from_secs(5));
        assert_eq!(results.len(), 6);
        // All six ran at once: none waited for another to finish.
        for (_, result, elapsed) in &results {
            assert!(matches!(result, IoResult::Ok { .. }), "{result:?}");
            assert!(*elapsed < Duration::from_millis(900), "took {elapsed:?}");
        }
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn test_thread_pool_limits_in_flight_per_owner_and_round_robins() {
        let (slow_url, slow_accepted) = slow_server(Duration::from_millis(400));
        let (fast_url, _) = slow_server(Duration::ZERO);
        let backend = ThreadPoolIoBackend::with_max_threads(4, 16);
        let busy = IoContext {
            owner: 1,
            max_in_flight: 2,
        };
        for raw in 0..6 {
            backend
                .register_for(
                    IoToken(raw),
                    http_get_request(&slow_url, Duration::from_secs(5)),
                    busy,
                )
                .unwrap();
        }
        let other = IoContext {
            owner: 2,
            max_in_flight: 2,
        };
        backend
            .register_for(
                IoToken(10),
                http_get_request(&fast_url, Duration::from_secs(5)),
                other,
            )
            .unwrap();

        let first = collect(&backend, 1, Duration::from_secs(1));
        assert_eq!(
            first[0].0,
            IoToken(10),
            "the other owner was not served first"
        );
        assert!(
            first[0].2 < Duration::from_millis(100),
            "took {:?}",
            first[0].2
        );
        // Only two of owner 1's requests have started.
        assert_eq!(slow_accepted.load(std::sync::atomic::Ordering::SeqCst), 2);
        let rest = collect(&backend, 6, Duration::from_secs(5));
        assert_eq!(rest.len(), 6);
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn test_thread_pool_fails_request_whose_deadline_passes_in_queue() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        // Reserve the only worker slot so only the timer can complete the job.
        let mut backend = publication_backend();
        let token = IoToken(2);
        let timeout = Duration::from_millis(300);
        let request = http_get_request(&url, timeout);
        let before = Instant::now();
        backend.register(token, request).unwrap();
        let after = Instant::now();
        let deadline = {
            let timers = backend.timers.lock();
            assert!(timers.pending.get(&token) == Some(&TimerKind::QueueDeadline));
            let work = backend.work.lock();
            let job = &work.queues[&IoContext::default().owner][0];
            assert_eq!(job.token, token);
            let deadline = job.deadline.unwrap();
            assert!((before + timeout..=after + timeout).contains(&deadline));
            assert_eq!(
                timers.deadlines.peek(),
                Some(&std::cmp::Reverse((deadline, token.0)))
            );
            deadline
        };

        let timers = Arc::clone(&backend.timers);
        let completed = Arc::clone(&backend.completed);
        let work = Arc::clone(&backend.work);
        backend.timer_thread = Some(std::thread::spawn(move || timers.run(&completed, &work)));

        // Guard against a missing completion, not scheduler latency after expiry.
        let end = Instant::now() + Duration::from_secs(5);
        while backend.completed.lock().is_empty() && Instant::now() < end {
            backend
                .completed
                .wait(end.saturating_duration_since(Instant::now()));
        }
        let results = backend.poll();
        assert_eq!(results.len(), 1);
        assert!(Instant::now() >= deadline, "queue timer fired early");
        assert_eq!(results[0].0, token);
        match &results[0].1 {
            IoResult::Err(message) => assert_eq!(
                message,
                "http_get: http: timeout: deadline passed while the request was queued"
            ),
            other => panic!("expected queue timeout, got {other:?}"),
        }
        assert!(backend.timers.lock().pending.is_empty());
        {
            let mut work = backend.work.lock();
            assert!(work.queues.is_empty());
            assert!(work.order.is_empty());
            assert!(work.in_flight.is_empty());
            assert!(work.take_next().is_none());
        }
        backend.stop_timers();
        assert!(backend.poll().is_empty());
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn upload_cancellation_after_dispatch_leaves_settlement_to_transport() {
        let budget = crate::budget::SharedBudget::with_used(4, 4);
        let reservation = UploadReservation::new(Some(budget.clone()), 4);
        assert!(reservation.begin_dispatch().is_ok());
        reservation.cancel();
        assert!(reservation.begin_dispatch().is_err());
        assert_eq!(reservation.undispatched().0, 0);
        assert_eq!(budget.remaining(), 0);
        assert_eq!(reservation.settle(1).0, 1);
        assert_eq!(budget.remaining(), 1);
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn upload_refunds_every_live_replacement_once() {
        let mut heap = crate::heap::Heap::new();
        heap.charge_io_bytes(4).unwrap();
        let reservation = heap.track_upload(4);
        let mut meters = Vec::new();
        for _ in 0..256 {
            heap.set_max_io_bytes(10);
            meters.push(heap.io_budget().unwrap().clone());
        }
        assert!(meters.iter().all(|budget| budget.remaining() == 6));
        assert_eq!(reservation.settle(2).0, 2);
        assert_eq!(reservation.settle(2).0, 0);
        assert!(meters.iter().all(|budget| budget.remaining() == 8));
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn upload_response_uses_the_last_live_meter_after_the_owner_exits() {
        let mut heap = crate::heap::Heap::new();
        heap.set_max_io_bytes(12);
        heap.charge_io_bytes(4).unwrap();
        let reservation = heap.track_upload(4);
        let sibling = heap.io_budget().unwrap().clone();
        assert_eq!(sibling.reserve_up_to(8), 8);
        heap.set_max_io_bytes(20);
        drop(heap);
        let (receipt, remaining) = reservation.settle_for_response(4);
        assert_eq!(receipt.0, 4);
        assert_eq!(sibling.remaining(), 4);
        assert_eq!(remaining, Some(4));
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn upload_response_observes_replacement_budget_before_reading() {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let timeout = Duration::from_secs(5);
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(timeout)).unwrap();
            for line in BufReader::new(&stream).lines() {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            stream.write_all(b"HTTP/1.1 417 Expectation Failed\r\nContent-Length: 20\r\n\r\n01234567890123456789").unwrap();
        });
        let mut heap = crate::heap::Heap::new();
        heap.set_max_io_bytes(100);
        let max_response = heap.http_response_limit();
        heap.charge_io_bytes(4).unwrap();
        let request = IoRequest::Http {
            method: "POST".into(),
            url: url.parse().unwrap(),
            headers: vec![("Expect".into(), "100-continue".into())],
            body: "data".into(),
            reservation: Some(heap.track_upload(4)),
            format: HttpResponseFormat::Text,
            max_response,
            timeouts: HttpTimeouts {
                connect: timeout,
                global: timeout,
            },
        };
        heap.set_max_io_bytes(6);
        let IoResult::Upload(completion) = execute_io_request(request) else {
            panic!("expected unread upload")
        };
        assert_eq!(completion.unread, 4);
        assert_eq!(heap.remaining_io_bytes(), Some(6));
        // Six admitted bytes and the overflow probe, not the whole body.
        assert!(
            matches!(*completion.result, IoResult::CountedErr { io_bytes: 7, .. }),
            "{:?}",
            completion.result
        );
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn backend_upload_receipt_reconciles_partial_and_full_transfers() {
        for unread in [0, 2, 4] {
            let mut heap = crate::heap::Heap::new();
            heap.set_max_io_bytes(4);
            heap.charge_io_bytes(4).unwrap();
            let reservation = heap.track_upload(4);
            let receipt = reservation.settle(unread);
            drop(reservation);
            assert_eq!(heap.remaining_io_bytes(), Some(unread));
            if unread == 2 {
                heap.set_max_io_bytes(4);
            }
            receipt
                .complete(IoResult::Ok {
                    value: SendableValue::Unit,
                    io_bytes: 0,
                })
                .deliver(&mut heap, None)
                .unwrap();
            assert_eq!(heap.io_bytes_used(), 4 - unread);
            assert_eq!(heap.remaining_io_bytes(), Some(unread));
        }
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn backend_upload_cancel_before_dispatch_refunds_shared_bytes() {
        let backend = publication_backend();
        let url = "http://example.invalid/";
        let budget = crate::budget::SharedBudget::with_used(4, 4);
        let IoRequest::HttpGet {
            url,
            max_response,
            timeouts,
        } = http_get_request(url, Duration::from_secs(5))
        else {
            unreachable!()
        };
        let upload = || IoRequest::Http {
            method: "POST".into(),
            url: url.clone(),
            headers: vec![],
            body: "data".into(),
            reservation: Some(UploadReservation::new(Some(budget.clone()), 4)),
            format: HttpResponseFormat::Text,
            max_response,
            timeouts,
        };
        backend.register(IoToken(2), upload()).unwrap();
        assert_eq!(budget.remaining(), 0);
        backend.cancel(IoToken(2));
        assert_eq!(budget.remaining(), 4);
        backend.work.shutdown();
        budget.try_charge(4).unwrap();
        assert!(backend.register(IoToken(3), upload()).is_err());
        assert_eq!(budget.remaining(), 4);
        assert!(backend.work.lock().queues.is_empty());
        assert!(backend.timers.lock().pending.is_empty());
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn test_thread_pool_cancel_removes_queued_request() {
        let (url, accepted) = slow_server(Duration::from_millis(300));
        let backend = ThreadPoolIoBackend::with_max_threads(1, 1);
        backend
            .register(IoToken(1), http_get_request(&url, Duration::from_secs(5)))
            .unwrap();
        // Wait until the only worker is busy with the first request, so the
        // second one stays queued.
        let start = Instant::now();
        while accepted.load(std::sync::atomic::Ordering::SeqCst) == 0
            && start.elapsed() < Duration::from_secs(1)
        {
            std::thread::sleep(Duration::from_millis(1));
        }
        backend
            .register(IoToken(2), http_get_request(&url, Duration::from_secs(5)))
            .unwrap();
        backend.cancel(IoToken(2));
        assert!(backend.work.lock().queues.is_empty());

        let results = collect(&backend, 2, Duration::from_secs(1));
        assert_eq!(results.len(), 1, "cancelled request completed: {results:?}");
        assert_eq!(results[0].0, IoToken(1));
        assert_eq!(accepted.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(backend.timers.lock().pending.is_empty());
    }
}
