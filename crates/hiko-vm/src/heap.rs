use crate::budget::SharedBudget;
use crate::io_limits::{IoLimits, ReadLimit};
use crate::value::{GcRef, HeapObject, HostHandleId, HostHandleKind, HostResource, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(feature = "builtin-json-reader")]
pub(crate) mod json_reader;

/// Error returned when a heap allocation exceeds the configured object limit.
#[derive(Debug, Clone)]
pub enum HeapLimitExceeded {
    /// Native payloads require their dedicated admission path (in every build).
    NativeAdmissionRequired,
    Objects {
        live: usize,
        limit: usize,
    },
    Bytes {
        used_bytes: usize,
        limit_bytes: usize,
        attempted_bytes: usize,
    },
    HostResources {
        kind: Option<String>,
        live: usize,
        limit: usize,
    },
}

#[derive(Debug, Clone)]
pub struct IoLimitExceeded {
    pub used_bytes: u64,
    pub limit_bytes: u64,
    pub attempted_bytes: u64,
}

impl std::fmt::Display for HeapLimitExceeded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NativeAdmissionRequired => {
                f.write_str("JSON reader allocation requires VM pre-admission")
            }
            Self::Objects { live, limit } => {
                write!(f, "heap limit exceeded: {live} objects (max {limit})")
            }
            Self::Bytes {
                used_bytes,
                limit_bytes,
                attempted_bytes,
            } => write!(
                f,
                "memory limit exceeded: {} bytes used + {} requested (max {})",
                used_bytes, attempted_bytes, limit_bytes
            ),
            Self::HostResources { kind, live, limit } => {
                if let Some(kind) = kind {
                    write!(
                        f,
                        "host resource limit exceeded for {kind}: {live} resources (max {limit})"
                    )
                } else {
                    write!(
                        f,
                        "host resource limit exceeded: {live} resources (max {limit})"
                    )
                }
            }
        }
    }
}

impl std::fmt::Display for IoLimitExceeded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "io limit exceeded: {} bytes used + {} requested (max {})",
            self.used_bytes, self.attempted_bytes, self.limit_bytes
        )
    }
}

/// Filesystem paths a process may use, with their directory capabilities
/// opened once. Child processes share the parent's policy, so a spawn does
/// not reopen the directories.
#[derive(Clone, Debug, Default)]
struct FsPolicy {
    /// Filesystem root for path enforcement (empty = unrestricted).
    root: String,
    /// Per-builtin filesystem folder allowlists.
    builtin_folders: HashMap<String, Vec<String>>,
    /// Preopened per-builtin filesystem directory capabilities.
    #[cfg(feature = "builtin-filesystem")]
    builtin_dirs: HashMap<String, Vec<CapAllowedDir>>,
    /// Only folders before the first refusal are candidates.
    /// If they all miss, report that refusal instead of a recoverable miss.
    #[cfg(feature = "builtin-filesystem")]
    preopen_errors: std::collections::HashMap<String, std::io::ErrorKind>,
}

#[cfg(feature = "builtin-filesystem")]
#[derive(Clone, Debug)]
pub struct CapAllowedDir {
    pub root: PathBuf,
    pub dir: Arc<cap_std::fs::Dir>,
}

#[cfg(feature = "builtin-filesystem")]
#[derive(Clone, Debug)]
pub struct CapFsCandidate {
    pub root: PathBuf,
    pub dir: Arc<cap_std::fs::Dir>,
    pub relative_path: PathBuf,
}

/// Open `path` beneath `dir` for reading. Every file read through a
/// filesystem policy goes through here.
///
/// On macOS, cap-std checks each path component itself, with several
/// syscalls per component; that made reading a file through a filesystem
/// policy about four times slower than `std::fs::read`. macOS 15 can enforce
/// the same rule in the kernel with `O_RESOLVE_BENEATH`, in one `openat`, so
/// it is tried first. Any failure, including an escape, falls back to
/// cap-std, so errors are reported exactly as before.
#[cfg(feature = "builtin-filesystem")]
pub(crate) fn open_for_read(
    dir: &cap_std::fs::Dir,
    path: &std::path::Path,
) -> std::io::Result<cap_std::fs::File> {
    #[cfg(target_os = "macos")]
    if let Some(file) = beneath::open_read(dir, path) {
        return Ok(file);
    }
    dir.open(path)
}

#[cfg(all(feature = "builtin-filesystem", target_os = "macos"))]
pub(crate) mod beneath {
    use rustix::fs::{Mode, OFlags, openat};
    use std::os::fd::AsFd;
    use std::path::Path;
    use std::sync::OnceLock;

    /// `O_RESOLVE_BENEATH` from `<sys/fcntl.h>`; rustix names it only for
    /// FreeBSD.
    const RESOLVE_BENEATH: OFlags = OFlags::from_bits_retain(0x0000_1000);

    /// Open `path` read-only, resolved by the kernel strictly beneath `dir`.
    /// `None` when the kernel does not enforce the flag or the open fails.
    pub(crate) fn open_read(dir: &cap_std::fs::Dir, path: &Path) -> Option<cap_std::fs::File> {
        if !supported(dir) {
            return None;
        }
        let fd = openat(
            dir.as_fd(),
            path,
            OFlags::RDONLY | OFlags::CLOEXEC | RESOLVE_BENEATH,
            Mode::empty(),
        )
        .ok()?;
        // Like cap-std's `open`, this also opens a directory; reading it
        // then fails.
        Some(cap_std::fs::File::from_std(std::fs::File::from(fd)))
    }

    /// Whether the kernel enforces `O_RESOLVE_BENEATH`: `..` must open
    /// without the flag and fail with it. A kernel that ignored the unknown
    /// flag would open it both times, and the fast path stays off. (macOS 15
    /// fails an escape with `EACCES`, although open(2) documents
    /// `ENOTCAPABLE`.)
    pub(crate) fn supported(dir: &cap_std::fs::Dir) -> bool {
        static SUPPORTED: OnceLock<bool> = OnceLock::new();
        *SUPPORTED.get_or_init(|| {
            let open_parent = |extra| {
                openat(
                    dir.as_fd(),
                    "..",
                    OFlags::RDONLY | OFlags::CLOEXEC | OFlags::DIRECTORY | extra,
                    Mode::empty(),
                )
            };
            open_parent(OFlags::empty()).is_ok() && open_parent(RESOLVE_BENEATH).is_err()
        })
    }
}

pub struct Heap {
    objects: Vec<Option<HeapObject>>,
    object_bytes: Vec<usize>,
    marks: Vec<bool>,
    free_list: Vec<u32>,
    alloc_since_gc: usize,
    gc_threshold: usize,
    max_objects: Option<usize>,
    /// Live tracked bytes across the process tree, when limited. This heap's
    /// share is `current_bytes`, which is returned on GC and on drop.
    memory_budget: Option<Arc<SharedBudget>>,
    current_bytes: usize,
    peak_bytes: usize,
    /// Committed allocations across collections; test/untimed metrics only.
    #[cfg(any(test, feature = "heap-metrics"))]
    successful_allocations: u64,
    #[cfg(any(test, feature = "heap-metrics"))]
    metrics_overflow: bool,
    #[cfg(feature = "heap-metrics")]
    metrics_registration: Option<crate::heap_metrics::HeapRegistration>,
    /// Independent test window; never resets the lifetime high-water mark.
    #[cfg(test)]
    phase_peak_bytes: Option<usize>,
    host_resources: HashMap<HostHandleId, HostResource>,
    #[cfg(all(test, feature = "builtin-json-reader"))]
    json_reader_test_fault: Option<json_reader::AdmissionStage>,
    next_host_handle_id: u64,
    io_bytes_used: u64,
    /// Cumulative I/O bytes across the process tree, when limited.
    io_budget: Option<Arc<SharedBudget>>,
    io_limits: IoLimits,
    /// Largest value one serialization across a process boundary may produce.
    max_message_bytes: u64,
    host_work_used: u64,
    /// Cumulative host work across the process tree, when limited.
    host_work_budget: Option<Arc<SharedBudget>>,
    /// Count of host resources by kind.
    host_resources_by_kind: HashMap<HostHandleKind, usize>,
    /// Peak host resource count observed during this heap's lifetime.
    peak_host_resources: usize,
    /// Peak host resource counts by kind observed during this heap's lifetime.
    peak_host_resources_by_kind: HashMap<HostHandleKind, usize>,
    /// Live host resources across the process tree, when limited. This
    /// heap's share is `host_resources.len()`, returned on GC and on drop.
    host_resource_budget: Option<Arc<SharedBudget>>,
    /// Live host resources of one kind across the process tree, by kind name.
    host_resource_kind_budgets: HashMap<String, Arc<SharedBudget>>,
    /// Filesystem policy, shared with child processes.
    fs: Arc<FsPolicy>,
    /// Compiled regexes, shared with child processes.
    #[cfg(feature = "builtin-regex")]
    regex_cache: Arc<crate::builtins::RegexCache>,
    /// Allowed HTTP hosts (empty = unrestricted).
    http_allowed_hosts: Vec<String>,
    /// Per-builtin HTTP host allowlists.
    http_allowed_hosts_by_builtin: HashMap<String, Vec<String>>,
    /// State of each configured extension, by extension name. Child
    /// processes share it.
    extension_states: HashMap<&'static str, crate::extension::ExtensionState>,
    /// Optional injected stdin content for embedded runtimes.
    stdin_override: Option<std::io::Cursor<Vec<u8>>>,
    /// Serialized form of heap objects already sent to a child process, so
    /// that spawning many children that capture the same value serializes it
    /// once. Heap objects are immutable, so an entry stays correct until its
    /// slot is freed or rewritten: collection and `set_closure_captures`
    /// clear the cache, and so does a change of `max_message_bytes`, which the
    /// cached values were checked against.
    sent: HashMap<GcRef, std::sync::Arc<crate::sendable::SendableValue>>,
    /// Host memory held by `sent`, bounded by [`SENT_CACHE_MAX_BYTES`].
    sent_bytes: usize,
}

/// Private block labels also let regression tests refuse an exact stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GcStage {
    Stack,
    Globals,
    Frames,
    Captures,
    Handlers,
    HiddenHandlers,
    Cache,
    ExtraRoots,
    ClearMarks,
    Reference,
    WorkItem,
    Outgoing,
    Commit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GcError(pub(crate) &'static str);
impl GcError {
    pub(crate) const SCRATCH: GcError = GcError("GC scratch allocation failed");
    pub(crate) fn message(self) -> &'static str {
        self.0
    }
}
pub(crate) fn gc_units(amount: usize) -> Option<u64> {
    u64::try_from(amount).ok()
}

/// Host memory the cache of sent values may hold before it is cleared.
const SENT_CACHE_MAX_BYTES: usize = 16 * 1024 * 1024;

impl Drop for Heap {
    fn drop(&mut self) {
        #[cfg(feature = "heap-metrics")]
        if let Some(registration) = self.metrics_registration.take() {
            registration.finish(
                self.successful_allocations,
                self.peak_bytes,
                self.metrics_overflow,
            );
        }
        #[cfg(feature = "builtin-json-reader")]
        self.drop_json_reader_payloads();
        // A finished process stops counting against its tree's memory, and
        // its host resources, dropped with it, against the tree's limits.
        if let Some(budget) = &self.memory_budget {
            budget.refund(self.current_bytes as u64);
        }
        if let Some(budget) = &self.host_resource_budget {
            budget.refund(self.host_resources.len() as u64);
        }
        for (&kind, &count) in &self.host_resources_by_kind {
            if let Some(budget) = self.host_resource_kind_budget(kind) {
                budget.refund(count as u64);
            }
        }
    }
}

impl Default for Heap {
    fn default() -> Self {
        Self::new()
    }
}

impl Heap {
    pub fn new() -> Self {
        Heap {
            objects: Vec::new(),
            object_bytes: Vec::new(),
            marks: Vec::new(),
            free_list: Vec::new(),
            alloc_since_gc: 0,
            gc_threshold: 1024,
            max_objects: None,
            memory_budget: None,
            current_bytes: 0,
            peak_bytes: 0,
            #[cfg(any(test, feature = "heap-metrics"))]
            successful_allocations: 0,
            #[cfg(any(test, feature = "heap-metrics"))]
            metrics_overflow: false,
            #[cfg(feature = "heap-metrics")]
            metrics_registration: crate::heap_metrics::register_heap(),
            #[cfg(test)]
            phase_peak_bytes: None,
            host_resources: HashMap::new(),
            #[cfg(all(test, feature = "builtin-json-reader"))]
            json_reader_test_fault: None,
            next_host_handle_id: 1,
            io_bytes_used: 0,
            io_budget: None,
            io_limits: IoLimits::default(),
            max_message_bytes: crate::sendable::DEFAULT_MAX_MESSAGE_BYTES,
            host_work_used: 0,
            host_work_budget: None,
            host_resources_by_kind: HashMap::new(),
            peak_host_resources: 0,
            peak_host_resources_by_kind: HashMap::new(),
            host_resource_budget: None,
            host_resource_kind_budgets: HashMap::new(),
            fs: Arc::default(),
            #[cfg(feature = "builtin-regex")]
            regex_cache: Arc::default(),
            http_allowed_hosts: Vec::new(),
            http_allowed_hosts_by_builtin: HashMap::new(),
            extension_states: HashMap::new(),
            stdin_override: None,

            sent: HashMap::new(),
            sent_bytes: 0,
        }
    }

    pub fn set_stdin_override(&mut self, input: String) {
        self.stdin_override = Some(std::io::Cursor::new(input.into_bytes()));
    }

    pub(crate) fn read_input(
        &mut self,
        line: bool,
    ) -> Result<Result<String, hiko_builtin_meta::StdioError>, String> {
        let mut input = self.stdin_override.take();
        let result = match &mut input {
            Some(reader) => self.read_from(reader, line),
            None => self.read_from(&mut std::io::stdin().lock(), line),
        };
        self.stdin_override = input;
        result
    }

    pub(crate) fn read_from(
        &mut self,
        reader: &mut impl std::io::BufRead,
        line: bool,
    ) -> Result<Result<String, hiko_builtin_meta::StdioError>, String> {
        use hiko_builtin_meta::{StdioError, StdioIoKind};
        let name = if line { "read_line" } else { "read_stdin" };
        let mut bytes = Vec::new();
        loop {
            let buf = match reader.fill_buf() {
                Ok([]) => break,
                Ok(buf) => buf,
                Err(e) => {
                    let cause =
                        StdioIoKind::operational(e.kind()).ok_or_else(|| format!("{name}: {e}"))?;
                    return Ok(Err(StdioError::Io(cause)));
                }
            };
            let end = line.then(|| buf.iter().position(|&b| b == b'\n')).flatten();
            let count = end.map_or(buf.len(), |i| i + 1);
            self.charge_io_bytes(count as u64)
                .map_err(|e| format!("{name}: {e}"))?;
            bytes
                .try_reserve(count)
                .map_err(|e| format!("{name}: {e}"))?;
            bytes.extend_from_slice(&buf[..count]);
            reader.consume(count);
            if end.is_some() {
                break;
            }
        }
        Ok(String::from_utf8(bytes)
            .map_err(|e| StdioError::InvalidUtf8(e.utf8_error().valid_up_to() as i64)))
    }

    pub fn read_stdin(&mut self) -> Result<String, String> {
        self.read_input(false)?
            .map_err(|cause| format!("read_stdin: {cause:?}"))
    }

    /// Release only bytes reserved before a write that the sink did not emit.
    pub(crate) fn release_unwritten(&mut self, bytes: u64) {
        if let Some(budget) = &self.io_budget {
            budget.refund(bytes);
        }
        self.release_local_unwritten(bytes);
    }

    /// Shared upload reservations settle independently of VM resumption.
    pub(crate) fn release_local_unwritten(&mut self, bytes: u64) {
        self.io_bytes_used -= bytes;
    }

    pub fn set_fs_root(&mut self, root: String) {
        Arc::make_mut(&mut self.fs).root = root;
        #[cfg(feature = "builtin-filesystem")]
        {
            self.rebuild_cap_dirs();
        }
    }

    pub fn fs_root(&self) -> &str {
        &self.fs.root
    }

    pub fn set_fs_builtin_folders(&mut self, folders: HashMap<String, Vec<String>>) {
        Arc::make_mut(&mut self.fs).builtin_folders = folders;
        #[cfg(feature = "builtin-filesystem")]
        {
            self.rebuild_cap_dirs();
        }
    }

    pub fn fs_builtin_folders(&self) -> &HashMap<String, Vec<String>> {
        &self.fs.builtin_folders
    }

    /// Use `parent`'s filesystem policy, including its open directory
    /// capabilities.
    pub fn share_fs_policy(&mut self, parent: &Heap) {
        self.fs = Arc::clone(&parent.fs);
    }

    /// Use `parent`'s regex cache, so a process tree compiles each pattern
    /// once.
    #[cfg(feature = "builtin-regex")]
    pub fn share_regex_cache(&mut self, parent: &Heap) {
        self.regex_cache = Arc::clone(&parent.regex_cache);
    }

    #[cfg(feature = "builtin-regex")]
    pub(crate) fn regex_cache(&self) -> &crate::builtins::RegexCache {
        &self.regex_cache
    }

    #[cfg(feature = "builtin-filesystem")]
    pub fn has_cap_fs_policy(&self) -> bool {
        !self.fs.root.is_empty() || !self.fs.builtin_folders.is_empty()
    }

    #[cfg(feature = "builtin-filesystem")]
    pub fn cap_candidates_for(
        &self,
        builtin: &str,
        path: &str,
    ) -> Result<Vec<CapFsCandidate>, String> {
        let dirs = self
            .fs
            .builtin_dirs
            .get(builtin)
            .ok_or_else(|| format!("builtin '{builtin}' has no filesystem permission"))?;
        if dirs.is_empty() {
            if let Some(err) = self.preopen_error(builtin) {
                return Err(format!("cannot preopen allowed folder: {err}"));
            }
            return Err(format!("builtin '{builtin}' has no allowed folders"));
        }
        let mut candidates = Vec::new();
        for allowed in dirs {
            if let Some(relative_path) = cap_relative_path_for(&allowed.root, path)? {
                candidates.push(CapFsCandidate {
                    root: allowed.root.clone(),
                    dir: Arc::clone(&allowed.dir),
                    relative_path,
                });
            }
        }
        if candidates.is_empty() {
            Err(format!("path '{path}' is outside allowed root/folders"))
        } else {
            Ok(candidates)
        }
    }

    #[cfg(feature = "builtin-filesystem")]
    pub(crate) fn preopen_error(&self, builtin: &str) -> Option<std::io::ErrorKind> {
        self.fs.preopen_errors.get(builtin).copied()
    }

    #[cfg(feature = "builtin-filesystem")]
    fn rebuild_cap_dirs(&mut self) {
        let fs = Arc::make_mut(&mut self.fs);
        fs.builtin_dirs.clear();
        fs.preopen_errors.clear();
        if fs.builtin_folders.is_empty() {
            if !fs.root.is_empty()
                && let Ok((root, dir)) = open_cap_dir(&fs.root)
            {
                let entry = CapAllowedDir {
                    root,
                    dir: Arc::new(dir),
                };
                for builtin in FILESYSTEM_BUILTIN_NAMES {
                    fs.builtin_dirs
                        .insert((*builtin).to_string(), vec![entry.clone()]);
                }
            }
            return;
        }

        for (builtin, folders) in &fs.builtin_folders {
            let mut dirs = Vec::new();
            for folder in folders {
                match open_cap_dir(folder) {
                    Ok((root, dir)) => dirs.push(CapAllowedDir {
                        root,
                        dir: Arc::new(dir),
                    }),
                    Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
                        fs.preopen_errors.insert(builtin.clone(), err.kind());
                        break;
                    }
                    Err(_) => continue,
                }
            }
            fs.builtin_dirs.insert(builtin.clone(), dirs);
        }
    }

    pub fn set_http_allowed_hosts(&mut self, hosts: Vec<String>) {
        self.http_allowed_hosts = hosts;
    }

    pub fn http_allowed_hosts(&self) -> &[String] {
        &self.http_allowed_hosts
    }

    pub fn set_http_allowed_hosts_by_builtin(&mut self, hosts: HashMap<String, Vec<String>>) {
        self.http_allowed_hosts_by_builtin = hosts;
    }

    pub fn http_allowed_hosts_by_builtin(&self) -> &HashMap<String, Vec<String>> {
        &self.http_allowed_hosts_by_builtin
    }

    /// Check if a path is within the allowed filesystem root.
    pub fn check_fs_path(&self, path: &str) -> Result<PathBuf, String> {
        resolve_fs_path(&self.fs.root, path)
    }

    /// Check if a path is allowed for a specific filesystem builtin.
    pub fn check_fs_path_for(&self, builtin: &str, path: &str) -> Result<PathBuf, String> {
        if self.fs.builtin_folders.is_empty() {
            return resolve_fs_path(&self.fs.root, path);
        }

        let folders = self
            .fs
            .builtin_folders
            .get(builtin)
            .ok_or_else(|| format!("builtin '{builtin}' has no filesystem permission"))?;
        resolve_fs_path_in_folders(folders, path).map_err(|e| format!("{builtin}: {e}"))
    }

    /// Resolve the configured folder roots for a specific filesystem builtin.
    pub fn allowed_fs_folders_for(&self, builtin: &str) -> Result<Vec<PathBuf>, String> {
        if self.fs.builtin_folders.is_empty() {
            if self.fs.root.is_empty() {
                return Ok(Vec::new());
            }
            return Ok(vec![
                canonicalize_with_missing_tail(Path::new(&self.fs.root))
                    .map_err(|e| format!("cannot resolve fs root '{}': {e}", self.fs.root))?,
            ]);
        }

        let folders = self
            .fs
            .builtin_folders
            .get(builtin)
            .ok_or_else(|| format!("builtin '{builtin}' has no filesystem permission"))?;
        if folders.is_empty() {
            return Err(format!("builtin '{builtin}' has no allowed folders"));
        }

        folders
            .iter()
            .map(|folder| {
                canonicalize_with_missing_tail(Path::new(folder))
                    .map_err(|e| format!("cannot resolve folder '{}': {e}", folder))
            })
            .collect()
    }

    /// Check if a URL's host is allowed.
    pub fn check_http_host(&self, url: &str) -> Result<(), String> {
        if self.http_allowed_hosts.is_empty() {
            return Ok(());
        }
        let host = parse_http_url_host(url)?;
        if self.http_allowed_hosts.iter().any(|h| h == &host) {
            Ok(())
        } else {
            Err(format!(
                "host '{}' not in allowed hosts: {:?}",
                host, self.http_allowed_hosts
            ))
        }
    }

    /// Only an empty global list means unrestricted access. An empty
    /// per-builtin grant denies every host, and a missing grant denies the call.
    pub(crate) fn http_host_grant(&self, builtin: &str) -> Result<Option<&[String]>, String> {
        if self.http_allowed_hosts_by_builtin.is_empty() {
            let hosts = self.http_allowed_hosts();
            return Ok((!hosts.is_empty()).then_some(hosts));
        }
        self.http_allowed_hosts_by_builtin
            .get(builtin)
            .map(|hosts| Some(hosts.as_slice()))
            .ok_or_else(|| format!("builtin '{builtin}' has no HTTP permission"))
    }

    /// Check if a URL's host is allowed for a specific HTTP builtin.
    pub fn check_http_host_for(&self, builtin: &str, url: &str) -> Result<(), String> {
        let Some(allowed_hosts) = self.http_host_grant(builtin)? else {
            return Ok(());
        };
        let host = parse_http_url_host(url)?;
        if allowed_hosts.contains(&host) {
            Ok(())
        } else if self.http_allowed_hosts_by_builtin.is_empty() {
            Err(format!(
                "host '{host}' not in allowed hosts: {allowed_hosts:?}"
            ))
        } else {
            Err(format!(
                "host '{}' not in allowed hosts for '{}': {:?}",
                host, builtin, allowed_hosts
            ))
        }
    }

    pub fn set_max_objects(&mut self, max: usize) {
        self.max_objects = Some(max);
    }

    pub fn max_objects(&self) -> Option<usize> {
        self.max_objects
    }

    /// Limit tracked heap memory. This starts a new budget, so call it on a
    /// root heap; children join their parent's budget through
    /// [`Heap::share_tree_budgets`].
    pub fn set_max_bytes(&mut self, max: usize) {
        self.memory_budget = Some(SharedBudget::with_used(
            max as u64,
            self.current_bytes as u64,
        ));
    }

    pub fn max_bytes(&self) -> Option<usize> {
        self.memory_budget
            .as_ref()
            .map(|budget| usize::try_from(budget.limit()).unwrap_or(usize::MAX))
    }

    /// Join `parent`'s memory, I/O, host-work and host-resource budgets, so
    /// that this heap and the parent's process tree draw from the same
    /// counters.
    pub fn share_tree_budgets(&mut self, parent: &Heap) {
        debug_assert_eq!(self.current_bytes, 0, "share budgets before allocating");
        debug_assert!(
            self.host_resources.is_empty(),
            "share budgets before allocating"
        );
        self.memory_budget = parent.memory_budget.clone();
        self.io_budget = parent.io_budget.clone();
        self.host_work_budget = parent.host_work_budget.clone();
        self.host_resource_budget = parent.host_resource_budget.clone();
        self.host_resource_kind_budgets = parent.host_resource_kind_budgets.clone();
    }

    /// The process tree's memory budget, when memory is limited.
    pub fn memory_budget(&self) -> Option<&Arc<SharedBudget>> {
        self.memory_budget.as_ref()
    }

    /// The process tree's I/O byte budget, when I/O is limited.
    pub fn io_budget(&self) -> Option<&Arc<SharedBudget>> {
        self.io_budget.as_ref()
    }

    /// The process tree's host-work budget, when host work is limited.
    pub fn host_work_budget(&self) -> Option<&Arc<SharedBudget>> {
        self.host_work_budget.as_ref()
    }

    /// Tracked bytes in use across the process tree, when memory is limited.
    fn tree_bytes(&self) -> usize {
        self.memory_budget
            .as_ref()
            .map_or(self.current_bytes, |budget| {
                usize::try_from(budget.used()).unwrap_or(usize::MAX)
            })
    }

    pub fn live_bytes(&self) -> usize {
        self.current_bytes
    }

    pub fn peak_bytes(&self) -> usize {
        self.peak_bytes
    }

    /// GC objects allocated so far, across collections; `hiko probe` reads it.
    #[cfg(any(test, feature = "heap-metrics"))]
    pub fn successful_allocations(&self) -> u64 {
        self.successful_allocations
    }

    #[cfg(test)]
    pub(crate) fn begin_test_phase(&mut self) {
        self.phase_peak_bytes = Some(self.current_bytes);
    }

    #[cfg(test)]
    pub(crate) fn end_test_phase(&mut self) -> usize {
        self.phase_peak_bytes.take().expect("active test phase")
    }

    pub fn set_max_io_bytes(&mut self, max: u64) {
        self.io_budget = Some(SharedBudget::with_used(max, self.io_bytes_used));
    }

    pub fn io_bytes_used(&self) -> u64 {
        self.io_bytes_used
    }

    pub fn max_io_bytes(&self) -> Option<u64> {
        self.io_budget.as_ref().map(|budget| budget.limit())
    }

    pub fn remaining_io_bytes(&self) -> Option<u64> {
        self.io_budget.as_ref().map(|budget| budget.remaining())
    }

    pub fn set_max_message_bytes(&mut self, max: u64) {
        self.max_message_bytes = max;
        self.forget_sent();
    }

    /// The serialized form of `r` cached by [`Heap::remember_sent`].
    pub(crate) fn sent(&self, r: GcRef) -> Option<std::sync::Arc<crate::sendable::SendableValue>> {
        self.sent.get(&r).cloned()
    }

    /// Cache the serialized form of `r`. A value too large for the cache is
    /// not kept; one that does not fit next to the others clears it first.
    pub(crate) fn remember_sent(
        &mut self,
        r: GcRef,
        value: std::sync::Arc<crate::sendable::SendableValue>,
        footprint: usize,
    ) {
        if footprint > SENT_CACHE_MAX_BYTES {
            return;
        }
        if self.sent_bytes + footprint > SENT_CACHE_MAX_BYTES {
            self.forget_sent();
        }
        self.sent_bytes += footprint;
        self.sent.insert(r, value);
    }

    fn forget_sent(&mut self) {
        self.sent.clear();
        self.sent_bytes = 0;
    }

    pub fn max_message_bytes(&self) -> u64 {
        self.max_message_bytes
    }

    pub fn set_io_limits(&mut self, limits: IoLimits) {
        self.io_limits = limits;
    }

    pub fn io_limits(&self) -> IoLimits {
        self.io_limits
    }

    /// Limit for reading one HTTP response body.
    pub fn http_response_limit(&self) -> ReadLimit {
        ReadLimit::new(
            self.io_limits.max_http_response_bytes,
            "max_http_response_bytes",
            self.remaining_io_bytes(),
        )
    }

    /// Limit for reading one file.
    pub fn file_read_limit(&self) -> ReadLimit {
        ReadLimit::new(
            self.io_limits.max_file_read_bytes,
            "max_file_read_bytes",
            self.remaining_io_bytes(),
        )
    }

    /// Limit for reading each of one `exec` call's stdout and stderr.
    pub fn exec_output_limit(&self) -> ReadLimit {
        ReadLimit::new(
            self.io_limits.max_exec_output_bytes,
            "max_exec_output_bytes",
            self.remaining_io_bytes(),
        )
    }

    /// A completed transfer cannot be rolled back. Even if another process
    /// spent part of the shared budget, consume its remainder before failing.
    pub(crate) fn charge_transferred_bytes(&mut self, bytes: u64) -> Result<(), IoLimitExceeded> {
        let Some(budget) = &self.io_budget else {
            return self.charge_io_bytes(bytes);
        };
        let (used_bytes, charged) = budget.reserve_with_usage(bytes);
        self.io_bytes_used = self.io_bytes_used.saturating_add(charged);
        if charged < bytes || used_bytes > budget.limit() {
            return Err(IoLimitExceeded {
                used_bytes,
                limit_bytes: budget.limit(),
                attempted_bytes: bytes,
            });
        }
        Ok(())
    }

    pub fn charge_io_bytes(&mut self, bytes: u64) -> Result<(), IoLimitExceeded> {
        if let Some(budget) = &self.io_budget {
            budget
                .try_charge(bytes)
                .map_err(|used_bytes| IoLimitExceeded {
                    used_bytes,
                    limit_bytes: budget.limit(),
                    attempted_bytes: bytes,
                })?;
        }
        self.io_bytes_used = self.io_bytes_used.saturating_add(bytes);
        Ok(())
    }

    /// Limit host work. Like [`Heap::set_max_bytes`], this starts a new budget.
    pub fn set_max_host_work(&mut self, max: u64) {
        self.host_work_budget = Some(SharedBudget::with_used(max, self.host_work_used));
    }

    /// Limit live host resources. Like [`Heap::set_max_bytes`], this starts a
    /// new budget for the tree, counting this heap's live resources.
    pub fn set_max_host_resources(&mut self, max: usize) {
        self.host_resource_budget = Some(SharedBudget::with_used(
            max as u64,
            self.host_resources.len() as u64,
        ));
    }

    /// Limit live host resources per kind name. Starts new budgets, like
    /// [`Heap::set_max_host_resources`].
    pub fn set_host_resource_limits(&mut self, limits: HashMap<String, usize>) {
        self.host_resource_kind_budgets = limits
            .into_iter()
            .map(|(name, max)| {
                let live = self
                    .host_resources_by_kind
                    .iter()
                    .filter(|&(&kind, _)| Self::host_handle_kind_name(kind) == name)
                    .map(|(_, &count)| count)
                    .sum::<usize>();
                (name, SharedBudget::with_used(max as u64, live as u64))
            })
            .collect();
    }

    pub fn max_host_resources(&self) -> Option<usize> {
        self.host_resource_budget
            .as_ref()
            .map(|budget| budget.limit() as usize)
    }

    pub fn host_resource_limits(&self) -> HashMap<String, usize> {
        self.host_resource_kind_budgets
            .iter()
            .map(|(name, budget)| (name.clone(), budget.limit() as usize))
            .collect()
    }

    fn host_resource_kind_budget(&self, kind: HostHandleKind) -> Option<&Arc<SharedBudget>> {
        self.host_resource_kind_budgets
            .get(Self::host_handle_kind_name(kind))
    }

    /// Return one resource of `kind` to the tree's budgets.
    fn release_host_resource_budgets(&self, kind: HostHandleKind) {
        if let Some(budget) = &self.host_resource_budget {
            budget.refund(1);
        }
        if let Some(budget) = self.host_resource_kind_budget(kind) {
            budget.refund(1);
        }
    }

    /// Count one inserted resource of `kind` and update the peaks.
    fn register_host_resource(&mut self, kind: HostHandleKind) {
        let count = self.host_resources_by_kind.entry(kind).or_insert(0);
        *count += 1;
        let count = *count;
        self.peak_host_resources = self.peak_host_resources.max(self.host_resources.len());
        self.peak_host_resources_by_kind
            .entry(kind)
            .and_modify(|peak| *peak = (*peak).max(count))
            .or_insert(count);
    }

    /// Release one removed resource's budgets and per-kind count.
    /// Peak counters are monotonic.
    fn unregister_host_resource(&mut self, kind: HostHandleKind) {
        self.release_host_resource_budgets(kind);
        let count = self.host_resources_by_kind.entry(kind).or_insert(0);
        *count = count.saturating_sub(1);
        if *count == 0 {
            self.host_resources_by_kind.remove(&kind);
        }
    }

    pub fn max_host_work(&self) -> Option<u64> {
        self.host_work_budget.as_ref().map(|budget| budget.limit())
    }

    pub fn host_work_used(&self) -> u64 {
        self.host_work_used
    }

    pub fn charge_host_work(&mut self, work: u64) -> Result<(), String> {
        if let Some(budget) = &self.host_work_budget {
            budget.try_charge(work).map_err(|used| {
                format!(
                    "host work budget exceeded: used {} limit {}",
                    used,
                    budget.limit()
                )
            })?;
        }
        self.host_work_used = self.host_work_used.saturating_add(work);
        Ok(())
    }

    pub fn ensure_can_allocate_bytes(
        &self,
        attempted_bytes: usize,
    ) -> Result<(), HeapLimitExceeded> {
        if let Some(limit_bytes) = self.max_bytes() {
            let used_bytes = self.tree_bytes();
            if used_bytes.saturating_add(attempted_bytes) > limit_bytes {
                return Err(HeapLimitExceeded::Bytes {
                    used_bytes,
                    limit_bytes,
                    attempted_bytes,
                });
            }
        }
        Ok(())
    }

    pub fn alloc_host_resource(
        &mut self,
        resource: HostResource,
    ) -> Result<Value, HeapLimitExceeded> {
        let kind = resource.kind();
        #[cfg(feature = "builtin-json-reader")]
        if kind == HostHandleKind::JsonReader {
            return Err(HeapLimitExceeded::NativeAdmissionRequired);
        }

        // Charge the tree's total, then its per-kind limit; all or nothing.
        if let Some(budget) = &self.host_resource_budget {
            budget
                .try_charge(1)
                .map_err(|live| HeapLimitExceeded::HostResources {
                    kind: None,
                    live: live as usize,
                    limit: budget.limit() as usize,
                })?;
        }
        if let Some(budget) = self.host_resource_kind_budget(kind)
            && let Err(live) = budget.try_charge(1)
        {
            let err = HeapLimitExceeded::HostResources {
                kind: Some(Self::host_handle_kind_name(kind).to_string()),
                live: live as usize,
                limit: budget.limit() as usize,
            };
            if let Some(total) = &self.host_resource_budget {
                total.refund(1);
            }
            return Err(err);
        }

        let id = HostHandleId(self.next_host_handle_id);
        self.next_host_handle_id = self.next_host_handle_id.saturating_add(1);
        self.host_resources.insert(id, resource);

        match self.alloc(HeapObject::HostHandle { kind, id }) {
            Ok(r) => {
                self.register_host_resource(kind);
                Ok(Value::Heap(r))
            }
            Err(err) => {
                self.host_resources.remove(&id);
                self.release_host_resource_budgets(kind);
                Err(err)
            }
        }
    }

    pub fn host_resource_count(&self) -> usize {
        self.host_resources.len()
    }

    pub fn host_resource_count_by_kind(&self, kind: HostHandleKind) -> usize {
        *self.host_resources_by_kind.get(&kind).unwrap_or(&0)
    }

    pub fn host_resource_peak_count(&self) -> usize {
        self.peak_host_resources
    }

    pub fn host_resource_peak_count_by_kind(&self, kind: HostHandleKind) -> usize {
        *self.peak_host_resources_by_kind.get(&kind).unwrap_or(&0)
    }

    fn host_handle_kind_name(kind: HostHandleKind) -> &'static str {
        match kind {
            #[cfg(feature = "builtin-json-reader")]
            HostHandleKind::JsonReader => "json_reader",
            HostHandleKind::Unsupported => "unsupported",
            HostHandleKind::Extension(kind) => kind,
        }
    }

    pub fn host_handle_from_value(
        &self,
        value: Value,
        expected_kind: HostHandleKind,
        expected_type: &str,
        context: &str,
    ) -> Result<HostHandleId, String> {
        match value {
            Value::Heap(r) => match self.get(r).map_err(|e| format!("{context}: {e}"))? {
                HeapObject::HostHandle { kind, id } if *kind == expected_kind => {
                    self.get_host_resource(*id, expected_kind, expected_type, context)?;
                    Ok(*id)
                }
                HeapObject::HostHandle { kind, .. } => Err(format!(
                    "{context}: expected {expected_type}, got host handle kind {kind:?}"
                )),
                _ => Err(format!("{context}: expected {expected_type}")),
            },
            _ => Err(format!("{context}: expected {expected_type}")),
        }
    }

    /// The native object behind an extension host handle of `kind`.
    pub fn extension_resource<T: std::any::Any + Send + Sync>(
        &self,
        value: Value,
        kind: &'static str,
        context: &str,
    ) -> Result<Arc<T>, String> {
        let expected = HostHandleKind::Extension(kind);
        let id = self.host_handle_from_value(value, expected, kind, context)?;
        match self.get_host_resource(id, expected, kind, context)? {
            HostResource::Extension { value, .. } => value
                .clone()
                .downcast::<T>()
                .map_err(|_| format!("{context}: {kind} host handle has an unexpected type")),
            #[cfg(feature = "builtin-json-reader")]
            HostResource::JsonReader(_) => Err(format!("{context}: expected {kind}")),
            HostResource::Unsupported => Err(format!("{context}: expected {kind}")),
        }
    }

    /// Allocate a host handle of extension kind `kind` around `value`.
    pub fn alloc_extension_resource(
        &mut self,
        kind: &'static str,
        value: Arc<dyn std::any::Any + Send + Sync>,
    ) -> Result<Value, String> {
        self.alloc_host_resource(HostResource::Extension { kind, value })
            .map_err(|e| e.to_string())
    }

    pub fn set_extension_state(
        &mut self,
        extension: &'static str,
        state: crate::extension::ExtensionState,
    ) {
        self.extension_states.insert(extension, state);
    }

    /// The state the run config gave extension `extension`, if it is
    /// configured and of type `T`.
    pub fn extension_state<T: std::any::Any + Send + Sync>(
        &self,
        extension: &str,
    ) -> Option<Arc<T>> {
        self.extension_states
            .get(extension)
            .and_then(|state| state.clone().downcast::<T>().ok())
    }

    pub fn extension_states(&self) -> &HashMap<&'static str, crate::extension::ExtensionState> {
        &self.extension_states
    }

    pub fn get_host_resource(
        &self,
        id: HostHandleId,
        expected_kind: HostHandleKind,
        expected_type: &str,
        context: &str,
    ) -> Result<&HostResource, String> {
        let resource = self
            .host_resources
            .get(&id)
            .ok_or_else(|| format!("{context}: dangling {expected_type} host handle"))?;
        if resource.kind() == expected_kind {
            Ok(resource)
        } else {
            Err(format!(
                "{context}: expected {expected_type}, host resource table entry is {:?}",
                resource.kind()
            ))
        }
    }

    pub fn alloc(&mut self, obj: HeapObject) -> Result<GcRef, HeapLimitExceeded> {
        let object_bytes = obj.estimated_bytes();
        if let Some(max) = self.max_objects {
            let live = self.live_count();
            if live >= max {
                return Err(HeapLimitExceeded::Objects { live, limit: max });
            }
        }
        if let Some(budget) = &self.memory_budget {
            budget
                .try_charge(object_bytes as u64)
                .map_err(|used_bytes| HeapLimitExceeded::Bytes {
                    used_bytes: usize::try_from(used_bytes).unwrap_or(usize::MAX),
                    limit_bytes: usize::try_from(budget.limit()).unwrap_or(usize::MAX),
                    attempted_bytes: object_bytes,
                })?;
        }
        Ok(self.alloc_charged(obj, object_bytes))
    }

    // Caller has admitted the complete operation; no budget check may fail here.
    fn alloc_charged(&mut self, obj: HeapObject, object_bytes: usize) -> GcRef {
        self.alloc_since_gc += 1;
        let idx = if let Some(idx) = self.free_list.pop() {
            self.objects[idx as usize] = Some(obj);
            self.object_bytes[idx as usize] = object_bytes;
            idx
        } else {
            let idx = self.objects.len() as u32;
            self.objects.push(Some(obj));
            self.object_bytes.push(object_bytes);
            self.marks.push(false);
            idx
        };
        self.current_bytes = self.current_bytes.saturating_add(object_bytes);
        self.peak_bytes = self.peak_bytes.max(self.current_bytes);
        #[cfg(any(test, feature = "heap-metrics"))]
        match self.successful_allocations.checked_add(1) {
            Some(count) => self.successful_allocations = count,
            None => self.metrics_overflow = true,
        }
        #[cfg(test)]
        if let Some(peak) = &mut self.phase_peak_bytes {
            *peak = (*peak).max(self.current_bytes);
        }
        GcRef(idx)
    }

    pub fn get(&self, r: GcRef) -> Result<&HeapObject, &'static str> {
        self.objects
            .get(r.0 as usize)
            .and_then(|slot| slot.as_ref())
            .ok_or("dangling GcRef")
    }

    /// Replace the captures of an existing closure. Only `MakeRecClosures`
    /// uses this, to point the closures of a recursive group at each other
    /// after all of them exist. The estimated size of a closure does not
    /// depend on its captures, so heap accounting is unchanged.
    pub fn set_closure_captures(
        &mut self,
        r: GcRef,
        new_captures: Arc<[Value]>,
    ) -> Result<(), &'static str> {
        match self
            .objects
            .get_mut(r.0 as usize)
            .and_then(|slot| slot.as_mut())
        {
            Some(HeapObject::Closure { captures, .. }) => *captures = new_captures,
            Some(_) => return Err("set_closure_captures: not a closure"),
            None => return Err("dangling GcRef"),
        }
        self.forget_sent();
        Ok(())
    }

    /// Any shared-byte or host-resource guard; PRESENCE, not current usage.
    /// Keep in sync with the budget fields this consults.
    fn has_resource_guards(&self) -> bool {
        self.memory_budget.is_some()
            || self.host_resource_budget.is_some()
            || !self.host_resource_kind_budgets.is_empty()
    }

    /// Resource guard presence preserves legacy cadence.
    fn effective_gc_threshold(&self) -> usize {
        if self.has_resource_guards() {
            self.gc_threshold
        } else {
            self.gc_threshold.max(self.objects.len() / 2)
        }
    }

    pub fn should_collect(&self) -> bool {
        self.alloc_since_gc >= self.effective_gc_threshold()
    }

    /// Suspension-boundary collection for long-lived processes.
    ///
    /// This runs earlier than the normal allocation-driven threshold so a
    /// process that allocates request-local garbage and then blocks or yields
    /// can reclaim it before the next allocation burst. Keep the floor high
    /// enough to avoid collecting on every tiny boundary.
    pub fn should_collect_at_boundary(&self) -> bool {
        let boundary_threshold = (self.effective_gc_threshold() / 4).max(256);
        self.alloc_since_gc >= boundary_threshold
    }

    /// Mark a single ref. Returns true if it was newly marked.
    fn mark(&mut self, r: GcRef) -> bool {
        let idx = r.0 as usize;
        if self.marks[idx] {
            return false;
        }
        self.marks[idx] = true;
        true
    }

    /// Legacy infallible heap-only API. Like the former Vec allocations, an
    /// allocation failure aborts; VM paths use try_collect and report it.
    pub fn collect(&mut self, roots: impl Iterator<Item = GcRef>) {
        if self.try_collect(roots, |_, _| Ok(())).is_err() {
            std::alloc::handle_alloc_error(std::alloc::Layout::new::<GcRef>());
        }
    }

    /// Mark in scratch state, then prepay and reserve the complete commit.
    /// An Err changes only scratch marks/capacities, never logical heap state.
    pub(crate) fn try_collect(
        &mut self,
        roots: impl Iterator<Item = GcRef>,
        mut debit: impl FnMut(GcStage, Option<u64>) -> Result<(), GcError>,
    ) -> Result<(), GcError> {
        debit(GcStage::ClearMarks, gc_units(self.objects.len()))?;
        self.marks.fill(false);
        let mut worklist: Vec<GcRef> = Vec::new();
        worklist
            .try_reserve(self.objects.len() / 4)
            .map_err(|_| GcError::SCRATCH)?;
        let mut children: Vec<GcRef> = Vec::new();
        for r in roots {
            debit(GcStage::Reference, Some(1))?;
            if self.mark(r) {
                worklist.try_reserve(1).map_err(|_| GcError::SCRATCH)?;
                worklist.push(r);
            }
        }
        while let Some(r) = worklist.pop() {
            // Popping owned scratch is free; the debit precedes all item work.
            debit(GcStage::WorkItem, Some(1))?;
            children.clear();
            if let Some(obj) = self.objects[r.0 as usize].as_ref() {
                let slots = obj.raw_gc_slots();
                debit(GcStage::Outgoing, gc_units(slots))?;
                children.try_reserve(slots).map_err(|_| GcError::SCRATCH)?;
                obj.for_each_gc_ref(|c| children.push(c));
            }
            worklist
                .try_reserve(children.len())
                .map_err(|_| GcError::SCRATCH)?;
            for &child in &children {
                debit(GcStage::Reference, Some(1))?;
                if self.mark(child) {
                    worklist.push(child);
                }
            }
        }
        // sent_bytes is cached SendableValue::footprint(), including scalar
        // nodes. The capacity term pays for empty-but-reserved cache scans.
        let commit = self
            .objects
            .len()
            .checked_mul(2)
            .and_then(|n| n.checked_add(self.sent.capacity()))
            .and_then(|n| n.checked_add(self.sent_bytes))
            .and_then(|n| n.checked_add(1))
            .and_then(gc_units);
        debit(GcStage::Commit, commit)?;
        self.free_list
            .try_reserve(self.objects.len().saturating_sub(self.free_list.len()))
            .map_err(|_| GcError::SCRATCH)?;
        // No checked failure below this boundary. Allocation/destructor panic
        // safety is deliberately not promised by the budget transaction.
        self.forget_sent();
        self.free_list.clear();
        let bytes_before = self.current_bytes;
        for i in 0..self.objects.len() {
            if self.objects[i].is_some() && !self.marks[i] {
                if let Some(&HeapObject::HostHandle { id, kind }) = self.objects[i].as_ref()
                    && self.host_resources.remove(&id).is_some()
                {
                    self.unregister_host_resource(kind);
                }
                self.current_bytes = self.current_bytes.saturating_sub(self.object_bytes[i]);
                self.objects[i] = None;
                self.object_bytes[i] = 0;
            }
            // Include vacancies from EVERY earlier sweep, exactly once.
            if self.objects[i].is_none() {
                self.free_list.push(i as u32);
            }
        }

        if let Some(budget) = &self.memory_budget {
            budget.refund((bytes_before - self.current_bytes) as u64);
        }
        self.alloc_since_gc = 0;
        let live_count = self.live_count();
        self.gc_threshold = live_count.saturating_mul(2).max(1024);
        Ok(())
    }

    pub fn live_count(&self) -> usize {
        self.objects.len() - self.free_list.len()
    }

    /// Number of heap slots, live or unreachable but not yet swept, whose
    /// object matches `pred`.
    #[cfg(test)]
    pub(crate) fn count_objects(&self, pred: impl Fn(&HeapObject) -> bool) -> usize {
        self.objects.iter().flatten().filter(|o| pred(o)).count()
    }
}

#[cfg(feature = "builtin-filesystem")]
const FILESYSTEM_BUILTIN_NAMES: &[&str] = &[
    "read_file",
    "read_file_bytes",
    "write_file",
    "file_exists",
    "list_dir",
    "remove_file",
    "create_dir",
    "is_dir",
    "is_file",
    "glob",
    "walk_dir",
];

#[cfg(feature = "builtin-filesystem")]
fn open_cap_dir(path: &str) -> std::io::Result<(PathBuf, cap_std::fs::Dir)> {
    let root = std::fs::canonicalize(path)?;
    let dir = cap_std::fs::Dir::open_ambient_dir(&root, cap_std::ambient_authority())?;
    Ok((root, dir))
}

#[cfg(feature = "builtin-filesystem")]
fn cap_relative_path_for(root: &Path, path: &str) -> Result<Option<PathBuf>, String> {
    let path = Path::new(path);
    if path.is_absolute() {
        if let Some(relative) = cap_relative_path_for_absolute_fast(root, path) {
            return Ok(Some(relative));
        }

        let resolved = canonicalize_with_missing_tail(path)
            .map_err(|e| format!("cannot resolve path '{}': {e}", path.display()))?;
        return match resolved.strip_prefix(root) {
            Ok(relative) => {
                validate_cap_relative_path(relative)?;
                Ok(Some(normalize_cap_relative_path(relative)))
            }
            Err(_) => Ok(None),
        };
    }
    validate_cap_relative_path(path)?;
    Ok(Some(normalize_cap_relative_path(path)))
}

#[cfg(feature = "builtin-filesystem")]
fn cap_relative_path_for_absolute_fast(root: &Path, path: &Path) -> Option<PathBuf> {
    let relative = path.strip_prefix(root).ok()?;
    validate_cap_relative_path(relative).ok()?;
    Some(normalize_cap_relative_path(relative))
}

#[cfg(feature = "builtin-filesystem")]
fn normalize_cap_relative_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        if let std::path::Component::Normal(part) = component {
            normalized.push(part);
        }
    }
    if normalized.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        normalized
    }
}

#[cfg(feature = "builtin-filesystem")]
pub(crate) fn validate_cap_relative_path(path: impl AsRef<Path>) -> Result<(), String> {
    let path = path.as_ref();
    if path.as_os_str().is_empty() {
        return Ok(());
    }
    if path.is_absolute() {
        return Err("absolute paths are not allowed for filesystem capabilities".into());
    }
    for component in path.components() {
        match component {
            std::path::Component::Normal(_) | std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                return Err("path contains parent-directory component outside allowed root".into());
            }
            std::path::Component::RootDir | std::path::Component::Prefix(_) => {
                return Err("absolute paths are not allowed for filesystem capabilities".into());
            }
        }
    }
    Ok(())
}

pub(crate) fn resolve_fs_path(fs_root: &str, path: &str) -> Result<PathBuf, String> {
    if fs_root.is_empty() {
        return Ok(PathBuf::from(path));
    }

    let root = std::fs::canonicalize(fs_root)
        .map_err(|e| format!("cannot resolve fs root '{}': {e}", fs_root))?;
    let target = if Path::new(path).is_absolute() {
        PathBuf::from(path)
    } else {
        root.join(path)
    };

    let resolved = canonicalize_with_missing_tail(&target)
        .map_err(|e| format!("cannot resolve path '{path}': {e}"))?;

    if !resolved.starts_with(&root) {
        return Err(format!(
            "path '{}' is outside allowed root '{}'",
            resolved.display(),
            root.display()
        ));
    }

    Ok(resolved)
}

pub(crate) fn resolve_fs_path_in_folders(
    folders: &[String],
    path: &str,
) -> Result<PathBuf, String> {
    if folders.is_empty() {
        return Err("no allowed folders configured".into());
    }

    let mut last_err = None;
    for folder in folders {
        match resolve_fs_path(folder, path) {
            Ok(resolved) => return Ok(resolved),
            Err(err) => last_err = Some(err),
        }
    }

    Err(last_err.unwrap_or_else(|| "path is outside allowed folders".into()))
}

pub(crate) fn parse_http_url_host(url: &str) -> Result<String, String> {
    #[cfg(feature = "builtin-http")]
    {
        hiko_common::request_host(url)
    }

    #[cfg(not(feature = "builtin-http"))]
    {
        let _ = url;
        Err("HTTP builtins are not enabled in this build".into())
    }
}

fn canonicalize_with_missing_tail(path: &Path) -> std::io::Result<PathBuf> {
    if path.exists() {
        return std::fs::canonicalize(path);
    }

    let mut tail = Vec::new();
    let mut cursor = path;

    loop {
        if cursor.exists() {
            let mut resolved = std::fs::canonicalize(cursor)?;
            for component in tail.iter().rev() {
                resolved.push(component);
            }
            return Ok(resolved);
        }

        let name = cursor.file_name().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no existing ancestor for path",
            )
        })?;
        tail.push(name.to_os_string());
        cursor = cursor.parent().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no existing ancestor for path",
            )
        })?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let unique = format!(
            "hiko-{}-{}-{}",
            name,
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let dir = std::env::temp_dir().join(unique);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(feature = "builtin-filesystem")]
    #[test]
    fn test_cap_relative_path_for_absolute_under_root() {
        let root = temp_dir("cap-fast-root");
        let canonical_root = std::fs::canonicalize(&root).unwrap();
        let path = canonical_root.join("nested").join("file.txt");

        let relative = cap_relative_path_for(&canonical_root, path.to_str().unwrap())
            .unwrap()
            .expect("path under root should match");
        assert_eq!(relative, PathBuf::from("nested").join("file.txt"));

        let _ = fs::remove_dir_all(root);
    }

    #[cfg(feature = "builtin-filesystem")]
    #[test]
    fn test_cap_relative_path_for_absolute_parent_component_falls_back() {
        let root = temp_dir("cap-fast-parent-root");
        let canonical_root = std::fs::canonicalize(&root).unwrap();
        fs::create_dir_all(canonical_root.join("nested")).unwrap();
        fs::write(canonical_root.join("file.txt"), "ok").unwrap();
        let path = canonical_root.join("nested").join("..").join("file.txt");

        let relative = cap_relative_path_for(&canonical_root, path.to_str().unwrap())
            .unwrap()
            .expect("canonical fallback should keep valid path under root");
        assert_eq!(relative, PathBuf::from("file.txt"));

        let _ = fs::remove_dir_all(root);
    }

    #[cfg(feature = "builtin-filesystem")]
    #[test]
    fn test_cap_relative_path_for_absolute_outside_root_returns_none() {
        let base = temp_dir("cap-fast-outside-base");
        let root = base.join("root");
        let outside = base.join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let canonical_root = std::fs::canonicalize(&root).unwrap();
        let path = outside.join("file.txt");
        fs::write(&path, "nope").unwrap();

        let relative = cap_relative_path_for(&canonical_root, path.to_str().unwrap()).unwrap();
        assert!(relative.is_none());

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn test_resolve_fs_path_rejects_parent_traversal() {
        let root = temp_dir("fs-traversal-root");
        let err = resolve_fs_path(root.to_str().unwrap(), "../escape.txt").unwrap_err();
        assert!(err.contains("outside allowed root"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn test_resolve_fs_path_allows_missing_child_within_root() {
        let root = temp_dir("fs-missing-root");
        let resolved = resolve_fs_path(root.to_str().unwrap(), "nested/new.txt").unwrap();
        let canonical_root = std::fs::canonicalize(&root).unwrap();
        assert_eq!(resolved, canonical_root.join("nested").join("new.txt"));
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn test_resolve_fs_path_rejects_symlink_escape() {
        use std::os::unix::fs::symlink;

        let base = temp_dir("fs-symlink-base");
        let root = base.join("root");
        let outside = base.join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secret.txt"), "secret").unwrap();
        symlink(&outside, root.join("link")).unwrap();

        let err = resolve_fs_path(root.to_str().unwrap(), "link/secret.txt").unwrap_err();
        assert!(err.contains("outside allowed root"));

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn test_check_fs_path_for_uses_builtin_folders() {
        let base = temp_dir("fs-builtin-folders");
        let allowed = base.join("allowed");
        let blocked = base.join("blocked");
        fs::create_dir_all(&allowed).unwrap();
        fs::create_dir_all(&blocked).unwrap();
        fs::write(allowed.join("file.txt"), "ok").unwrap();

        let mut heap = Heap::new();
        let mut folders = HashMap::new();
        folders.insert(
            "read_file".to_string(),
            vec![allowed.to_string_lossy().to_string()],
        );
        heap.set_fs_builtin_folders(folders);

        let resolved = heap
            .check_fs_path_for("read_file", "file.txt")
            .expect("file under allowed folder should resolve");
        assert!(resolved.ends_with("allowed/file.txt"));

        let err = heap
            .check_fs_path_for(
                "read_file",
                blocked.join("file.txt").to_string_lossy().as_ref(),
            )
            .unwrap_err();
        assert!(err.contains("outside allowed root"));

        let _ = fs::remove_dir_all(base);
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn test_check_http_host_for_uses_builtin_hosts() {
        let mut heap = Heap::new();
        let mut hosts = HashMap::new();
        hosts.insert("http_get".to_string(), vec!["api.example.com".to_string()]);
        hosts.insert("http_json".to_string(), vec![]);
        heap.set_http_allowed_hosts_by_builtin(hosts);
        assert!(
            heap.check_http_host_for("http_json", "https://api.example.com")
                .unwrap_err()
                .contains("not in allowed hosts")
        );
        assert!(
            heap.check_http_host_for("http_bytes", "invalid")
                .unwrap_err()
                .contains("no HTTP permission")
        );

        heap.check_http_host_for("http_get", "https://api.example.com/v1/ok")
            .expect("allowed host should pass");

        let err = heap
            .check_http_host_for("http_get", "https://evil.example.com/nope")
            .unwrap_err();
        assert!(err.contains("not in allowed hosts"));
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn test_check_http_host_rejects_userinfo_spoofed_url() {
        let mut heap = Heap::new();
        heap.set_http_allowed_hosts(vec!["localhost".to_string()]);

        let err = heap
            .check_http_host("http://localhost:80@evil.example/path")
            .unwrap_err();
        assert!(err.contains("evil.example"));
    }

    // The tree-budget tests use `Unsupported`, the only host resource kind.
    fn test_resource() -> HostResource {
        HostResource::Unsupported
    }

    fn child_of(parent: &Heap) -> Heap {
        let mut child = Heap::new();
        child.share_tree_budgets(parent);
        child
    }

    #[test]
    fn host_resource_limit_is_shared_by_the_process_tree() {
        let mut parent = Heap::new();
        parent.set_max_host_resources(2);
        let mut child = child_of(&parent);
        let mut grandchild = child_of(&child);

        parent.alloc_host_resource(test_resource()).unwrap();
        child.alloc_host_resource(test_resource()).unwrap();
        let err = grandchild.alloc_host_resource(test_resource()).unwrap_err();
        assert_eq!(
            err.to_string(),
            "host resource limit exceeded: 2 resources (max 2)"
        );
        assert!(parent.alloc_host_resource(test_resource()).is_err());

        // A process that ends returns its resources to the tree.
        drop(child);
        grandchild.alloc_host_resource(test_resource()).unwrap();
        assert!(parent.alloc_host_resource(test_resource()).is_err());
    }

    #[test]
    fn host_resource_kind_limit_is_shared_by_the_process_tree() {
        let mut parent = Heap::new();
        parent.set_max_host_resources(10);
        parent.set_host_resource_limits(HashMap::from([("unsupported".to_string(), 1)]));
        let mut child = child_of(&parent);

        parent.alloc_host_resource(test_resource()).unwrap();
        let err = child.alloc_host_resource(test_resource()).unwrap_err();
        assert_eq!(
            err.to_string(),
            "host resource limit exceeded for unsupported: 1 resources (max 1)"
        );
        // The failed kind charge did not keep its charge on the total.
        assert_eq!(parent.host_resource_budget.as_ref().unwrap().used(), 1);
        assert_eq!(child.host_resource_count(), 0);
    }

    #[test]
    fn collected_host_resource_returns_capacity_to_the_tree() {
        let mut parent = Heap::new();
        parent.set_max_host_resources(1);
        parent.set_host_resource_limits(HashMap::from([("unsupported".to_string(), 1)]));
        let mut child = child_of(&parent);

        child.alloc_host_resource(test_resource()).unwrap();
        assert!(parent.alloc_host_resource(test_resource()).is_err());
        child.collect(std::iter::empty());
        assert_eq!(child.host_resource_count(), 0);
        parent.alloc_host_resource(test_resource()).unwrap();
        // Per-process peaks are unchanged by the tree budget.
        assert_eq!(child.host_resource_peak_count(), 1);
        assert_eq!(parent.host_resource_peak_count(), 1);
    }

    #[test]
    fn repeated_sweep_keeps_every_vacancy_and_allows_the_next_limited_allocation() {
        let mut heap = Heap::new();
        heap.set_max_objects(2);
        let retained = heap.alloc(HeapObject::String("retained".into())).unwrap();
        heap.alloc(HeapObject::String("garbage".into())).unwrap();
        heap.collect(std::iter::once(retained));
        heap.collect(std::iter::once(retained));
        heap.alloc(HeapObject::String("replacement".into()))
            .expect("the pre-existing vacant slot must remain reusable");
        assert_eq!(heap.live_count(), 2);
        assert!(heap.free_list.is_empty());
    }

    #[test]
    fn repeated_sweeps_rebuild_complete_unique_free_slots_for_varied_arenas() {
        for size in [0, 1, 2, 17, 100] {
            let mut heap = Heap::new();
            let refs: Vec<_> = (0..size)
                .map(|_| heap.alloc(HeapObject::String("cell".into())).unwrap())
                .collect();
            let roots: Vec<_> = refs.iter().step_by(3).copied().collect();
            for _ in 0..5 {
                heap.collect(roots.iter().copied());
                let vacancies: std::collections::HashSet<_> = heap
                    .objects
                    .iter()
                    .enumerate()
                    .filter_map(|(i, object)| object.is_none().then_some(i as u32))
                    .collect();
                assert_eq!(heap.free_list.len(), vacancies.len());
                assert_eq!(
                    heap.free_list
                        .iter()
                        .copied()
                        .collect::<std::collections::HashSet<_>>(),
                    vacancies
                );
                assert_eq!(heap.live_count(), roots.len());
                heap.alloc(HeapObject::String("temporary".into())).unwrap();
            }
            for _ in 0..3 {
                heap.collect(std::iter::empty());
                assert_eq!(heap.live_count(), 0);
                assert_eq!(heap.free_list.len(), heap.objects.len());
            }
        }
    }

    fn spike_heap() -> Heap {
        let mut heap = Heap::new();
        for _ in 0..16_384 {
            heap.alloc(HeapObject::String("spike".into())).unwrap();
        }
        heap.collect(std::iter::empty());
        assert_eq!(heap.gc_threshold, 1024);
        heap
    }

    #[test]
    fn unguarded_spike_cadence_and_boundary_share_the_arena_floor() {
        let mut heap = spike_heap();
        assert_eq!(heap.effective_gc_threshold(), 8192);
        heap.alloc_since_gc = 1024;
        assert!(!heap.should_collect());
        assert!(!heap.should_collect_at_boundary());
        heap.alloc_since_gc = 2048;
        assert!(!heap.should_collect());
        assert!(heap.should_collect_at_boundary());
        heap.alloc_since_gc = 8192;
        assert!(heap.should_collect());
    }

    #[test]
    fn guard_presence_is_dynamic_including_empty_kinds_later_sharing_and_siblings() {
        let mut heap = spike_heap();
        heap.alloc_since_gc = 1024;
        heap.set_max_objects(1);
        heap.set_max_io_bytes(1);
        heap.set_max_host_work(1);
        assert!(
            !heap.should_collect(),
            "unrelated limits do not disable amortization"
        );
        heap.set_host_resource_limits(HashMap::from([("unused-kind".into(), 0)]));
        assert_eq!(heap.host_resource_count(), 0);
        assert!(
            heap.should_collect(),
            "presence, not local use or matching kind"
        );
        heap.set_host_resource_limits(HashMap::new());
        assert!(!heap.should_collect());
        heap.set_max_host_resources(0);
        assert!(heap.should_collect());
        heap.share_tree_budgets(&Heap::new());
        assert!(!heap.should_collect());
        heap.set_max_bytes(0);
        assert!(heap.should_collect());
        assert!(heap.should_collect_at_boundary());
        let mut parent = Heap::new();
        parent.set_max_host_resources(1);
        parent.alloc_host_resource(test_resource()).unwrap();
        heap.share_tree_budgets(&parent);
        assert_eq!(heap.host_resource_count(), 0);
        assert_eq!(heap.host_resource_budget.as_ref().unwrap().used(), 1);
        assert!(heap.should_collect());
        drop(parent);
        assert_eq!(heap.host_resource_budget.as_ref().unwrap().used(), 0);
        assert!(heap.should_collect(), "refund does not remove a guard");
        heap.share_tree_budgets(&Heap::new());
        assert!(!heap.should_collect());
    }

    #[test]
    fn raw_gc_slot_sizing_counts_scalars_and_duplicate_edges_before_filtering() {
        let mut heap = Heap::new();
        let reference = heap.alloc(HeapObject::String("leaf".into())).unwrap();
        let fields: crate::value::Fields = [
            Value::Int(1),
            Value::Unit,
            Value::Heap(reference),
            Value::Heap(reference),
        ]
        .into_iter()
        .collect();
        let tuple = HeapObject::Tuple(fields.clone());
        assert_eq!(tuple.raw_gc_slots(), 4);
        let mut edges = 0;
        tuple.for_each_gc_ref(|_| edges += 1);
        assert_eq!(edges, 2);
        assert_eq!(
            HeapObject::Data {
                tag: 0,
                fields: fields.clone()
            }
            .raw_gc_slots(),
            4
        );
        assert_eq!(
            HeapObject::Closure {
                proto_idx: 0,
                captures: fields.to_vec().into()
            }
            .raw_gc_slots(),
            4
        );
        assert_eq!(HeapObject::String("scalar".into()).raw_gc_slots(), 0);
    }

    #[test]
    fn test_phase_counts_commits_not_refusals_and_preserves_lifetime_peak() {
        let mut heap = Heap::new();
        let object = || HeapObject::String("payload".into());
        let bytes = object().estimated_bytes();
        heap.alloc(object()).unwrap();
        heap.alloc(object()).unwrap();
        assert_eq!(heap.successful_allocations(), 2);
        assert_eq!(heap.peak_bytes(), 2 * bytes);
        heap.collect(std::iter::empty());
        assert_eq!(heap.successful_allocations(), 2);
        assert_eq!(heap.live_bytes(), 0);
        heap.begin_test_phase();
        heap.alloc(object()).unwrap();
        heap.set_max_objects(1);
        assert!(matches!(
            heap.alloc(object()),
            Err(HeapLimitExceeded::Objects { .. })
        ));
        assert_eq!(heap.successful_allocations(), 3);
        assert_eq!(heap.end_test_phase(), bytes);
        assert_eq!(heap.peak_bytes(), 2 * bytes);
        // The phase starts at retained bytes, not zero, even without allocations.
        heap.begin_test_phase();
        heap.set_max_objects(2);
        heap.set_max_bytes(bytes);
        assert!(matches!(
            heap.alloc(object()),
            Err(HeapLimitExceeded::Bytes { .. })
        ));
        assert_eq!(heap.successful_allocations(), 3);
        assert_eq!(heap.end_test_phase(), bytes);
        assert_eq!(heap.peak_bytes(), 2 * bytes);
        heap.collect(std::iter::empty());
        heap.alloc(object()).unwrap();
        assert_eq!(heap.successful_allocations(), 4);
        assert_eq!(heap.peak_bytes(), 2 * bytes);
        assert!(!heap.metrics_overflow);
    }

    #[cfg(feature = "heap-metrics")]
    #[test]
    fn exported_counter_survives_gc_excludes_refusals_and_keeps_lifetime_peak() {
        use crate::heap_metrics::{Collector, ExportConfig};
        let collector = Collector::default();
        let mut heap = Heap::new();
        heap.metrics_registration = Some(collector.register());
        let object = || HeapObject::String("payload".into());
        let bytes = object().estimated_bytes();
        heap.alloc(object()).unwrap();
        heap.alloc(object()).unwrap();
        heap.collect(std::iter::empty());
        heap.begin_test_phase();
        heap.alloc(object()).unwrap();
        heap.set_max_objects(1);
        assert!(heap.alloc(object()).is_err());
        heap.set_max_objects(2);
        heap.set_max_bytes(bytes);
        assert!(heap.alloc(object()).is_err());
        assert_eq!(heap.end_test_phase(), bytes);
        drop(heap);
        let mut empty = Heap::new();
        empty.metrics_registration = Some(collector.register());
        drop(empty);
        let artifact = collector
            .snapshot(&ExportConfig {
                path: "unused.json".into(),
                nonce: "heap-test".into(),
                profile: "untimed".into(),
            })
            .unwrap();
        assert_eq!(artifact.successful_gc_object_allocations, 3);
        assert_eq!(
            artifact.max_per_heap_estimated_retained_bytes,
            (2 * bytes) as u64
        );
        assert_eq!(artifact.heaps[0].successful_gc_object_allocations, 3);
        assert_eq!(artifact.heaps[1].successful_gc_object_allocations, 0);
        assert_eq!(artifact.heaps[1].estimated_retained_bytes_peak, 0);
    }

    #[cfg(feature = "heap-metrics")]
    #[test]
    fn allocation_counter_overflow_latches_incomplete_without_refusing_allocation() {
        use crate::heap_metrics::{Collector, ExportConfig};
        let collector = Collector::default();
        let mut heap = Heap::new();
        heap.metrics_registration = Some(collector.register());
        heap.successful_allocations = u64::MAX;
        heap.alloc(HeapObject::String("still commits".into()))
            .unwrap();
        assert_eq!(heap.successful_allocations, u64::MAX);
        assert!(heap.metrics_overflow);
        assert_eq!(heap.live_count(), 1);
        drop(heap);
        assert!(
            collector
                .snapshot(&ExportConfig {
                    path: "unused.json".into(),
                    nonce: "overflow".into(),
                    profile: "untimed".into()
                })
                .is_err()
        );
    }

    #[test]
    fn failed_host_handle_allocation_returns_its_charge() {
        let mut heap = Heap::new();
        heap.set_max_host_resources(5);
        heap.set_host_resource_limits(HashMap::from([("unsupported".to_string(), 5)]));
        heap.set_max_objects(0);
        assert!(heap.alloc_host_resource(test_resource()).is_err());
        assert_eq!(heap.host_resource_count(), 0);
        assert_eq!(heap.host_resource_budget.as_ref().unwrap().used(), 0);
        assert_eq!(heap.host_resource_kind_budgets["unsupported"].used(), 0);
    }

    #[test]
    fn setting_host_resource_limits_counts_live_resources() {
        let mut heap = Heap::new();
        heap.alloc_host_resource(test_resource()).unwrap();
        heap.set_max_host_resources(1);
        heap.set_host_resource_limits(HashMap::from([("unsupported".to_string(), 3)]));
        assert_eq!(heap.host_resource_kind_budgets["unsupported"].used(), 1);
        assert!(heap.alloc_host_resource(test_resource()).is_err());
    }

    #[test]
    fn test_allowed_fs_folders_for_allows_missing_configured_folder() {
        let base = temp_dir("fs-allowed-missing-folder");
        let missing = base.join("build").join("nested");

        let mut heap = Heap::new();
        let mut folders = HashMap::new();
        folders.insert(
            "create_dir".to_string(),
            vec![missing.to_string_lossy().to_string()],
        );
        heap.set_fs_builtin_folders(folders);

        let folders = heap
            .allowed_fs_folders_for("create_dir")
            .expect("missing configured folder should still resolve");
        assert_eq!(folders.len(), 1);
        assert!(folders[0].ends_with("build/nested"));

        let _ = fs::remove_dir_all(base);
    }
}
