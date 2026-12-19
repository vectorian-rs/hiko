//! Bytecode VM entry point and shared VM state.
//!
//! The implementation is split into focused submodules:
//!
//! - `runtime_bridge`: runtime-visible slice transitions and process creation
//! - `dispatch`: opcode interpreter and stack helpers
//! - `builtins`: builtin registration and runtime-aware builtin dispatch
//! - `gc`: allocation helpers and root-set management
//! - `host`: output sinks, stdin, and `exec`

#[cfg(test)]
use smallvec::smallvec;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use hiko_compile::chunk::{Chunk, CompiledProgram, Constant, EffectMeta, FunctionProto};
use hiko_compile::op::{
    HANDLER_CLAUSE_PROVIDER, Op, REC_CAPTURE_GROUP, REC_CAPTURE_LOCAL, REC_CAPTURE_UPVALUE,
};

use crate::heap::Heap;
use crate::process::ProcessFailure;
use crate::value::{BuiltinEntry, ClauseAction, Fields, GcRef, HandlerClause, HeapObject, Value};
use crate::verify::VerificationError;
#[cfg(any(test, not(feature = "register-vm")))]
use crate::verify::verify_program;

mod builtins;
mod child_globals;
mod dispatch;
mod gc;
mod host;
#[cfg(feature = "builtin-json-reader")]
pub(crate) mod json_reader;
#[cfg(feature = "register-vm")]
mod register;
#[cfg(feature = "register-vm")]
use register::RegisterCode;
#[cfg(test)]
mod gc_tests;
#[cfg(feature = "register-vm")]
#[doc(hidden)]
pub mod register_check;
#[cfg(all(test, feature = "builtin-default"))]
mod report_order_tests;
mod runtime_bridge;
#[cfg(test)]
mod stdlib_growth_tests;
#[cfg(all(test, feature = "builtin-default"))]
mod stream_tests;

pub use host::{ExecJob, OutputSink, StderrOutputSink, StdoutOutputSink};
pub use runtime_bridge::{RunResult, RuntimeRequest};

/// Default hard limit on the VM value stack, measured in `Value` slots.
///
/// This is a fixed runtime guard today; unlike heap and fuel, it is not yet
/// configurable through `VMBuilder`.
pub const DEFAULT_MAX_STACK_SLOTS: usize = 64 * 1024;

/// Default hard limit on the VM call-frame stack.
///
/// This is a fixed runtime guard today; unlike heap and fuel, it is not yet
/// configurable through `VMBuilder`.
pub const DEFAULT_MAX_CALL_FRAMES: usize = 65_536;

/// Default hard limit on installed effect handlers.
pub const DEFAULT_MAX_HANDLER_FRAMES: usize = 65_536;

pub(crate) const TAG_NIL: u16 = 0;
pub(crate) const TAG_CONS: u16 = 1;

#[derive(Debug)]
pub struct RuntimeError {
    pub message: String,
}

impl RuntimeError {
    pub fn is_fuel_exhausted(&self) -> bool {
        self.message.starts_with("fuel exhausted")
    }

    pub fn is_runtime_request(&self) -> bool {
        self.message == "runtime request"
    }

    pub fn is_heap_limit(&self) -> bool {
        self.message.starts_with("heap limit exceeded")
    }
}

struct CallFrame {
    proto_idx: usize,
    ip: usize,
    base: usize,
    captures: Captures,
}

/// The captured values a frame's function sees. Most calls are direct calls
/// to top-level functions with no captures; `Empty` gives them a frame
/// without touching a reference count.
#[derive(Clone, Debug, Default)]
pub(super) enum Captures {
    #[default]
    Empty,
    Closure(Arc<[Value]>),
}

impl From<Arc<[Value]>> for Captures {
    fn from(captures: Arc<[Value]>) -> Self {
        if captures.is_empty() {
            Captures::Empty
        } else {
            Captures::Closure(captures)
        }
    }
}

impl std::ops::Deref for Captures {
    type Target = [Value];

    #[inline(always)]
    fn deref(&self) -> &[Value] {
        match self {
            Captures::Empty => &[],
            Captures::Closure(captures) => captures,
        }
    }
}

struct HandlerFrame {
    call_frame_idx: usize,
    stack_base: usize,
    clauses: Vec<HandlerClause>,
    proto_idx: usize,
    captures: Captures,
}

/// Handlers hidden while a provider clause runs: the handler whose clause
/// it is and every handler inside it. They come back when the clause frame
/// returns.
struct HiddenHandlers {
    clause_frame_idx: usize,
    handlers: Vec<HandlerFrame>,
}

/// The heap string of each string constant already loaded, by function and
/// constant index, so a `Const` of a string allocates once. Function `i` is
/// row `i + 1`; the main chunk (`usize::MAX`) is row 0.
#[derive(Default)]
struct StringCache {
    rows: Vec<Vec<Option<GcRef>>>,
}

impl StringCache {
    #[inline]
    fn get(&self, proto_idx: usize, idx: usize) -> Option<GcRef> {
        *self.rows.get(proto_idx.wrapping_add(1))?.get(idx)?
    }

    fn insert(&mut self, proto_idx: usize, idx: usize, r: GcRef) {
        let row = proto_idx.wrapping_add(1);
        if self.rows.len() <= row {
            self.rows.resize_with(row + 1, Vec::new);
        }
        let row = &mut self.rows[row];
        if row.len() <= idx {
            row.resize(idx + 1, None);
        }
        row[idx] = Some(r);
    }

    fn values(&self) -> impl Iterator<Item = GcRef> + '_ {
        self.rows.iter().flatten().filter_map(|r| *r)
    }
}

/// A file as it is at one moment. `exec` compares a call's program with the
/// allowed executable this way, and checks again just before spawning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FileIdentity {
    path: PathBuf,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    /// Status-change time (seconds, nanoseconds) and size, which change when
    /// the file is written in place.
    #[cfg(unix)]
    ctime: (i64, i64),
    len: u64,
}

/// An executable the exec policy allows, as it was when the policy was
/// applied, held open (`pin`) for as long as the VM and its children hold
/// the policy. An open file's inode cannot be freed, so it cannot be
/// reused: a file created at the same path always has a different
/// `(dev, ino)`, whatever the timestamp granularity (#160).
#[derive(Clone, Debug)]
pub(super) struct AllowedExecutable {
    id: FileIdentity,
    /// `None` for an execute-only file (no read permission at all), which
    /// the VM cannot open.
    #[allow(dead_code, reason = "held open, not read: it keeps the inode alive")]
    pin: Option<Arc<std::fs::File>>,
    /// How `exec` runs it, decided once when the policy is applied.
    via: ExecVia,
}

/// How `exec` starts an allowed executable.
#[derive(Clone, Debug)]
pub(super) enum ExecVia {
    /// The pinned file itself, as `/proc/self/fd/N` (Linux): a file swapped
    /// in at the path after the check cannot run.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "Linux only"))]
    Descriptor(std::path::PathBuf),
    /// The path, checked just before the spawn. The reason is reported when
    /// the policy is applied, where the descriptor would be expected.
    Path(&'static str),
}

/// The exec policy with each command resolved, shared with child processes.
#[derive(Debug, Default)]
pub(super) struct ResolvedExecPolicy {
    /// Each rule with the executable it names. An `allowed_commands` entry
    /// is a rule with no fixed arguments and any rest.
    rules: Vec<(crate::builder::ExecArgvRule, AllowedExecutable)>,
    /// Configured commands that did not resolve, for error messages.
    errors: Vec<String>,
    /// Allowed executables with weaker protection than the platform gives
    /// (not held open, or run by path on Linux), for the embedder to report.
    notes: Vec<String>,
}

/// How the VM dispatches a builtin call. Most builtins are `Plain`: the VM
/// calls the function and pushes its result. The others need the VM itself
/// (output, processes, exec) or suspend for async I/O.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BuiltinKind {
    Composite,
    Plain,
    Checked(hiko_builtin_meta::IntegerDomain),
    Native(Option<hiko_builtin_meta::IntegerDomain>),
    Print,
    Println,
    Eprint,
    Eprintln,
    Exec,
    Spawn,
    Await,
    AwaitResult,
    AwaitAll,
    Cancel,
    WaitAny,
    Sleep,
    HttpGet,
    Http(HttpFormat),
    ReadFile,
    /// An async extension builtin, by index into `BuiltinTable::async_fns`.
    Async(u16),
    #[cfg(feature = "builtin-json-reader")]
    JsonReader(json_reader::ReaderOp),
}

/// `HttpResponseFormat` without its data, so `BuiltinKind` stays `Copy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HttpFormat {
    Text,
    Json,
    Msgpack,
    Bytes,
}

impl BuiltinKind {
    fn of(name: &str) -> Self {
        #[cfg(feature = "builtin-json-reader")]
        if let Some(op) = json_reader::ReaderOp::of(name) {
            return Self::JsonReader(op);
        }
        match name {
            "print" => Self::Print,
            "println" => Self::Println,
            "eprint" => Self::Eprint,
            "eprintln" => Self::Eprintln,
            "exec" => Self::Exec,
            "spawn" => Self::Spawn,
            "await_process" => Self::Await,
            "await_process_result" => Self::AwaitResult,
            "fiber_await_all" => Self::AwaitAll,
            "cancel" => Self::Cancel,
            "wait_any" => Self::WaitAny,
            "sleep" => Self::Sleep,
            "http_get" => Self::HttpGet,
            "http" => Self::Http(HttpFormat::Text),
            "http_json" => Self::Http(HttpFormat::Json),
            "http_msgpack" => Self::Http(HttpFormat::Msgpack),
            "http_bytes" => Self::Http(HttpFormat::Bytes),
            "read_file" => Self::ReadFile,
            _ if hiko_builtin_meta::nested_result_guard(name) => Self::Composite,
            _ => hiko_builtin_meta::builtin_result_domain(name).map_or(Self::Plain, Self::Checked),
        }
    }
}

/// The builtins a VM can call, with the name each is registered under.
#[derive(Clone, Default)]
struct BuiltinTable {
    native: Option<crate::extension::NativeBudgets>,
    entries: Vec<BuiltinEntry>,
    /// `Value::Builtin(id)` for each entry, so lookups can hand out a
    /// reference.
    values: Vec<Value>,
    /// Builtin id by name; a later registration of a name replaces it.
    by_name: HashMap<Arc<str>, u16>,
    /// Dispatch kind of each entry, by builtin id.
    kinds: Vec<BuiltinKind>,
    /// The VM-thread half of each async extension builtin.
    async_fns: Vec<crate::extension::AsyncBuiltinFn>,
}

/// Cold entry metadata. `Some` also marks an active, uncapped entry; the
/// canonical remaining credit lives separately on VM for the dispatch hot path.
struct ActiveFuel {
    grant: Option<Arc<crate::budget::SharedBudget>>,
}

impl ActiveFuel {
    fn debit_gc(&self, remaining: &mut Option<u64>, cost: Option<u64>) -> Result<(), &'static str> {
        if let Some(grant) = &self.grant {
            // FuelEntry always pairs a grant with a concrete reservation; an
            // unlimited-remaining lease with a grant is unconstructible.
            debug_assert!(remaining.is_some());
            let cost = cost.ok_or(crate::process::FUEL_EXHAUSTED_MESSAGE)?;
            let available = remaining.unwrap_or(0);
            let local = available.min(cost);
            // Charge the deficit FIRST: a refusal leaves local credit refundable.
            let deficit = cost - local;
            if deficit != 0 {
                grant
                    .try_charge(deficit)
                    .map_err(|_| crate::process::FUEL_EXHAUSTED_MESSAGE)?;
            }
            *remaining = Some(available - local);
        } else if let Some(remaining) = remaining {
            // A quantum is not a persistent cap. Finish this synchronous block,
            // then the next dispatch observes zero and yields normally.
            *remaining = remaining.saturating_sub(cost.unwrap_or(u64::MAX));
        }
        Ok(())
    }
}
/// Borrowing the VM through an entry guard permits a safe, unwind-proof refund
/// without raw pointers, shared per-opcode atomics, or making VM !Send.
struct FuelEntry<'a> {
    vm: &'a mut VM,
}
impl<'a> FuelEntry<'a> {
    fn new(vm: &'a mut VM, quantum: Option<u64>) -> Result<Self, RuntimeError> {
        let grant = vm.fuel_budget.clone();
        let remaining = if let Some(budget) = &grant {
            let reserved = budget.reserve_up_to(quantum.unwrap_or(u64::MAX));
            if reserved == 0 {
                vm.abandon_runtime_request();
                return Err(RuntimeError {
                    message: crate::process::FUEL_EXHAUSTED_MESSAGE.into(),
                });
            }
            Some(reserved)
        } else {
            quantum
        };
        vm.fuel_remaining = remaining;
        vm.fuel_entry = Some(ActiveFuel { grant });
        Ok(Self { vm })
    }
}
impl Drop for FuelEntry<'_> {
    fn drop(&mut self) {
        self.vm.settle_fuel_entry();
    }
}

/// What verification leaves for execution: register code with
/// `register-vm`, nothing otherwise.
#[derive(Default)]
struct Loaded {
    #[cfg(feature = "register-vm")]
    register_code: RegisterCode,
}

pub struct VM {
    /// The previous opcode executed, for `opcode_stats`.
    #[cfg(feature = "opcode-stats")]
    last_op: u8,
    pub(crate) heap: Heap,
    pub(crate) stack: Vec<Value>,
    frames: Vec<CallFrame>,
    /// Global values by slot; `None` until this VM defines or loads the
    /// global. Grown to `global_names.len()` on first use, so a child that
    /// reads no globals allocates nothing for them.
    globals: Vec<Option<Value>>,
    /// VM name of each global slot, from the compiled program.
    global_names: Arc<[Arc<str>]>,
    /// Globals this VM defined with `SetGlobal`, by slot.
    defined_globals: HashMap<usize, child_globals::DefinedGlobal>,
    /// Globals inherited from the parent process, loaded on first use.
    inherited_globals: Option<Arc<child_globals::GlobalSnapshot>>,
    /// Snapshot for the next spawned child; cleared when a global is defined.
    spawn_snapshot: Option<Arc<child_globals::GlobalSnapshot>>,
    protos: Arc<[FunctionProto]>,
    main_chunk: Arc<Chunk>,
    main_n_locals: u16,
    /// Register code for the functions that translate; shared with child
    /// VMs. See `register.rs`.
    #[cfg(feature = "register-vm")]
    register_code: Arc<RegisterCode>,
    /// Fuel already paid towards the register instruction a fuel yield
    /// stopped on.
    #[cfg(feature = "register-vm")]
    register_paid: u32,
    output: Option<Vec<String>>,
    /// Shared with child processes; only a VM that is being set up
    /// registers builtins, so the table is never copied after a spawn.
    builtins: Arc<BuiltinTable>,
    handlers: Vec<HandlerFrame>,
    hidden_handlers: Vec<HiddenHandlers>,
    string_cache: StringCache,
    /// Reused buffer for `ConcatString`, so a concatenation allocates only
    /// the new string's shared payload.
    concat_buf: String,
    /// Canonical hot remaining credit for the active dispatch entry. `None`
    /// means uncapped dispatch, not necessarily an inactive entry.
    fuel_remaining: Option<u64>,
    /// Cold active-entry marker and original granting Arc. Neither this nor
    /// remaining credit is inherited by children or retained across slices.
    fuel_entry: Option<ActiveFuel>,
    /// First checked GC failure is terminal, even after cancellation/set_fuel.
    gc_failure: Option<String>,
    #[cfg(test)]
    gc_test_fault: Option<crate::heap::GcStage>,
    #[cfg(test)]
    gc_test_trace: Option<Vec<(crate::heap::GcStage, Option<u64>)>>,
    /// Persistent total fuel budget from `VMBuilder::max_fuel` / `set_fuel`.
    ///
    /// Unlike `fuel_remaining`, this carries across scheduling slices. Child VMs share
    /// it, so the whole process tree draws from one budget.
    fuel_budget: Option<Arc<crate::budget::SharedBudget>>,
    /// This process's place in its tree's live-process count.
    live_process_slot: Option<crate::budget::BudgetSlot>,
    /// Live-process and total-spawn budgets for the process tree.
    process_budgets: crate::budget::ProcessBudgets,
    exec_policy: Arc<ResolvedExecPolicy>,
    /// When true, I/O builtins suspend via `RuntimeRequest::Io` instead of blocking.
    async_io: bool,
    /// Pending runtime request from a process/runtime builtin.
    pending_runtime_request: Option<RuntimeRequest>,
    /// Effect metadata from compiled program (name → tag).
    pub(crate) effect_metadata: Arc<[EffectMeta]>,
    /// Cooperative cancellation flag. Checked at suspension points.
    cancelled: bool,
    startup_error: Option<String>,
    output_sink: Option<Arc<dyn OutputSink>>,
    error_sink: Option<Arc<dyn OutputSink>>,
}

/// Equality of two values that are not both heap values.
fn scalars_equal(a: Value, b: Value) -> bool {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Word(x), Value::Word(y)) => x == y,
        (Value::Pid(x), Value::Pid(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Char(x), Value::Char(y)) => x == y,
        (Value::Unit, Value::Unit) => true,
        _ => false,
    }
}

pub(crate) fn values_equal(a: Value, b: Value, heap: &Heap) -> bool {
    // Comparing scalars, the common case, must not allocate the worklist.
    let (Value::Heap(ra), Value::Heap(rb)) = (a, b) else {
        return scalars_equal(a, b);
    };
    if ra == rb {
        return true;
    }
    // Two strings, the common heap case, need no worklist.
    if let (Ok(HeapObject::String(sa)), Ok(HeapObject::String(sb))) = (heap.get(ra), heap.get(rb)) {
        return sa == sb;
    }
    let mut worklist: smallvec::SmallVec<[(Value, Value); 8]> = smallvec::smallvec![(a, b)];

    while let Some((left, right)) = worklist.pop() {
        match (left, right) {
            (Value::Heap(ra), Value::Heap(rb)) => {
                if ra == rb {
                    continue;
                }
                let (Ok(obj_a), Ok(obj_b)) = (heap.get(ra), heap.get(rb)) else {
                    return false;
                };
                match (obj_a, obj_b) {
                    (HeapObject::String(sa), HeapObject::String(sb)) if sa == sb => {}
                    (HeapObject::Tuple(ta), HeapObject::Tuple(tb)) => {
                        if ta.len() != tb.len() {
                            return false;
                        }
                        worklist.extend(ta.iter().copied().zip(tb.iter().copied()));
                    }
                    (
                        HeapObject::Data {
                            tag: ta,
                            fields: fa,
                        },
                        HeapObject::Data {
                            tag: tb,
                            fields: fb,
                        },
                    ) => {
                        if ta != tb || fa.len() != fb.len() {
                            return false;
                        }
                        worklist.extend(fa.iter().copied().zip(fb.iter().copied()));
                    }
                    _ => return false,
                }
            }
            (left, right) if scalars_equal(left, right) => {}
            _ => return false,
        }
    }

    true
}

// Compile-time assertion: VM must be Send for multi-threaded scheduling.
const _: () = {
    fn _assert_send<T: Send>() {}
    fn _check() {
        _assert_send::<VM>();
    }
};

impl VM {
    /// Create a VM with all builtins enabled (convenience for CLI use).
    pub fn new(program: CompiledProgram) -> Self {
        let mut vm = Self::from_program(program);
        vm.register_builtins();
        vm
    }

    /// Create a VM with all builtins enabled after validating the compiled program.
    pub fn try_new(program: CompiledProgram) -> Result<Self, VerificationError> {
        let mut vm = Self::try_from_program(program)?;
        vm.register_builtins();
        Ok(vm)
    }

    /// Create a VM with no builtins (for builder/embedding use).
    pub fn from_program(program: CompiledProgram) -> Self {
        match Self::verify(&program) {
            Ok(loaded) => Self::from_loaded(program, None, loaded),
            Err(err) => Self::from_loaded(program, Some(err.to_string()), Loaded::default()),
        }
    }

    pub(crate) fn from_program_with_host(
        program: CompiledProgram,
        host: crate::extension::NativeHost,
    ) -> Self {
        let mut vm = Self::from_program(program);
        Arc::make_mut(&mut vm.builtins).native = host.budgets();
        vm
    }

    /// Create a VM with no builtins (for builder/embedding use) after validation.
    pub fn try_from_program(program: CompiledProgram) -> Result<Self, VerificationError> {
        let loaded = Self::verify(&program)?;
        Ok(Self::from_loaded(program, None, loaded))
    }

    /// Verify `program`, decoding each chunk once. With `register-vm`, the
    /// verified chunks are translated as they pass; a program that fails
    /// verification never runs.
    fn verify(program: &CompiledProgram) -> Result<Loaded, VerificationError> {
        #[cfg(feature = "register-vm")]
        {
            RegisterCode::verify_and_translate(program)
                .map(|register_code| Loaded { register_code })
        }
        #[cfg(not(feature = "register-vm"))]
        {
            verify_program(program).map(|()| Loaded {})
        }
    }

    #[cfg_attr(not(feature = "register-vm"), allow(unused_variables))]
    fn from_loaded(
        program: CompiledProgram,
        startup_error: Option<String>,
        loaded: Loaded,
    ) -> Self {
        Self::from_parts(
            program,
            startup_error,
            #[cfg(feature = "register-vm")]
            Arc::new(loaded.register_code),
        )
    }

    fn from_parts(
        program: CompiledProgram,
        startup_error: Option<String>,
        #[cfg(feature = "register-vm")] register_code: Arc<RegisterCode>,
    ) -> Self {
        VM {
            #[cfg(feature = "register-vm")]
            register_code,
            #[cfg(feature = "register-vm")]
            register_paid: 0,
            heap: Heap::new(),
            stack: Vec::with_capacity(32),
            frames: Vec::with_capacity(16),
            globals: Vec::new(),
            global_names: program.globals,
            defined_globals: HashMap::new(),
            inherited_globals: None,
            spawn_snapshot: None,
            effect_metadata: program.effects,
            protos: program.functions,
            main_n_locals: program.main_n_locals,
            main_chunk: program.main,
            output: None,
            builtins: Arc::default(),
            handlers: Vec::with_capacity(4),
            hidden_handlers: Vec::new(),
            string_cache: StringCache::default(),
            #[cfg(feature = "opcode-stats")]
            last_op: crate::opcode_stats::START,
            concat_buf: String::new(),
            fuel_remaining: None,
            fuel_entry: None,
            gc_failure: None,
            #[cfg(test)]
            gc_test_fault: None,
            #[cfg(test)]
            gc_test_trace: None,
            fuel_budget: None,
            live_process_slot: None,
            process_budgets: Default::default(),
            exec_policy: Arc::default(),
            async_io: false,
            pending_runtime_request: None,
            cancelled: false,
            startup_error,
            output_sink: None,
            error_sink: None,
        }
    }

    /// Push a value onto the stack (used by runtime to inject results).
    pub fn push_value(&mut self, value: Value) {
        self.stack.push(value);
    }

    /// Look up an effect tag by name from compiled metadata.
    pub fn effect_tag_by_name(&self, name: &str) -> Option<u16> {
        self.effect_metadata
            .iter()
            .find(|e| e.name == name)
            .map(|e| e.tag)
    }

    /// Set the filesystem root for path enforcement.
    pub fn set_fs_root(&mut self, root: String) {
        self.heap.set_fs_root(root);
    }

    /// Set per-builtin filesystem folder allowlists.
    pub fn set_fs_builtin_folders(&mut self, folders: HashMap<String, Vec<String>>) {
        self.heap.set_fs_builtin_folders(folders);
    }

    /// Set allowed HTTP hosts.
    pub fn set_http_allowed_hosts(&mut self, hosts: Vec<String>) {
        self.heap.set_http_allowed_hosts(hosts);
    }

    /// Set per-builtin HTTP host allowlists.
    pub fn set_http_allowed_hosts_by_builtin(&mut self, hosts: HashMap<String, Vec<String>>) {
        self.heap.set_http_allowed_hosts_by_builtin(hosts);
    }

    /// Check if a filesystem path is within the allowed root.
    /// Returns the canonicalized path or an error.
    pub fn check_fs_path(&self, path: &str) -> Result<std::path::PathBuf, String> {
        self.heap.check_fs_path(path)
    }

    /// Check if a URL's host is in the allowed hosts list.
    pub fn check_http_host(&self, url: &str) -> Result<(), String> {
        self.heap.check_http_host(url)
    }

    /// Set the maximum heap size (in number of objects).
    pub fn set_max_heap(&mut self, max: usize) {
        self.heap.set_max_objects(max);
    }

    /// Set the work limit (currently measured as opcode executions).
    /// This sets both the per-run fuel and the persistent budget.
    pub fn set_max_work(&mut self, work: u64) {
        self.set_fuel(work);
    }

    /// Set the fuel limit (max opcode executions).
    /// This remains as a compatibility alias for `set_max_work`.
    pub fn set_fuel(&mut self, fuel: u64) {
        self.settle_fuel_entry();
        self.fuel_budget = Some(crate::budget::SharedBudget::new(fuel));
    }

    /// Clear both entry fields before refunding once to the original grant,
    /// even if the persistent budget was replaced while this entry was active.
    fn settle_fuel_entry(&mut self) {
        let remaining = self.fuel_remaining.take();
        if let Some(entry) = self.fuel_entry.take()
            && let Some(grant) = entry.grant
        {
            grant.refund(remaining.unwrap_or(0));
        }
    }

    /// Set the maximum number of spawned processes alive at once in this
    /// process tree. The root process is not counted.
    pub fn set_max_live_processes(&mut self, max: u64) {
        self.process_budgets.live = Some(crate::budget::SharedBudget::new(max));
    }

    /// Set the maximum number of processes this process tree may spawn in
    /// total.
    pub fn set_max_spawns(&mut self, max: u64) {
        self.process_budgets.spawns = Some(crate::budget::SharedBudget::new(max));
    }

    /// Explicit stack/translated configurations for runtime-boundary probes.
    #[cfg(all(test, feature = "builtin-process"))]
    pub(crate) fn test_engine_vms(program: &CompiledProgram) -> Vec<Self> {
        #[cfg(feature = "register-vm")]
        {
            register_check::both_codes(program)
                .unwrap()
                .iter()
                .map(|code| {
                    let mut vm = register_check::vm(program, code);
                    vm.set_max_work(100_000_000);
                    vm
                })
                .collect()
        }
        #[cfg(not(feature = "register-vm"))]
        {
            let mut vm = Self::new(program.clone());
            vm.set_max_work(100_000_000);
            vec![vm]
        }
    }

    pub(crate) fn join_group_budget(&self) -> &Arc<crate::budget::SharedBudget> {
        &self.process_budgets.join_groups
    }

    /// Construction-only configuration. The public policy surface is
    /// VMBuilder, so no live VM can replace/reset a shared group budget.
    pub(crate) fn configure_join_group_bytes(&mut self, bytes: u64) {
        self.process_budgets.join_groups = crate::budget::SharedBudget::new(bytes);
    }

    /// Set the largest value one spawn capture or child result may serialize
    /// to.
    pub fn set_max_message_bytes(&mut self, max: u64) {
        self.heap.set_max_message_bytes(max);
    }

    /// Set the maximum tracked heap memory in bytes.
    pub fn set_max_memory_bytes(&mut self, max: usize) {
        self.heap.set_max_bytes(max);
    }

    /// Set the maximum cumulative I/O bytes charged to this VM.
    pub fn set_max_io_bytes(&mut self, max: u64) {
        self.heap.set_max_io_bytes(max);
    }

    /// Set per-operation I/O timeouts and size limits.
    pub fn set_io_limits(&mut self, limits: crate::io_limits::IoLimits) {
        self.heap.set_io_limits(limits);
    }

    pub fn io_limits(&self) -> crate::io_limits::IoLimits {
        self.heap.io_limits()
    }

    /// Set the maximum host-work budget for CPU-bound builtin operations.
    pub fn set_max_host_work(&mut self, max: u64) {
        self.heap.set_max_host_work(max);
    }

    /// Set the maximum total host resources.
    pub fn set_max_host_resources(&mut self, max: usize) {
        self.heap.set_max_host_resources(max);
    }

    /// Set per-kind host resource limits.
    pub fn set_host_resource_limits(&mut self, limits: HashMap<String, usize>) {
        self.heap.set_host_resource_limits(limits);
    }

    /// The latest top-level binding of `name`, or the builtin of that name.
    /// The compiler stores a binding that shadows an earlier one, or a
    /// builtin, as `name$1`, `name$2`, ...
    pub fn get_global(&self, name: &str) -> Option<&Value> {
        // Reused storage removes unread identities from this table, so suffixes
        // need not be contiguous. Ignore slots not defined at this point in execution.
        self.global_names
            .iter()
            .enumerate()
            .filter_map(|(slot, global)| {
                let version = if global.as_ref() == name {
                    0
                } else {
                    global
                        .strip_prefix(name)?
                        .strip_prefix('$')?
                        .parse::<usize>()
                        .ok()?
                };
                Some((version, self.globals.get(slot)?.as_ref()?))
            })
            .max_by_key(|(version, _)| *version)
            .map(|(_, value)| value)
            .or_else(|| {
                self.builtins
                    .by_name
                    .get(name)
                    .map(|&id| &self.builtins.values[id as usize])
            })
    }

    pub fn get_output(&self) -> &[String] {
        self.output.as_deref().unwrap_or(&[])
    }

    /// The process tree's fuel budget, when fuel is limited.
    pub fn fuel_budget(&self) -> Option<&Arc<crate::budget::SharedBudget>> {
        self.fuel_budget.as_ref()
    }

    pub fn heap(&self) -> &Heap {
        &self.heap
    }

    pub fn stack(&self) -> &[Value] {
        &self.stack
    }

    pub fn effect_metadata(&self) -> &[EffectMeta] {
        &self.effect_metadata
    }

    pub fn enable_output_capture(&mut self) {
        if self.output.is_none() {
            self.output = Some(Vec::new());
        }
    }

    pub fn disable_output_capture(&mut self) {
        self.output = None;
    }

    pub fn heap_live_count(&self) -> usize {
        self.heap.live_count()
    }

    pub fn heap_live_bytes(&self) -> usize {
        self.heap.live_bytes()
    }

    pub fn heap_peak_bytes(&self) -> usize {
        self.heap.peak_bytes()
    }

    pub fn io_bytes_used(&self) -> u64 {
        self.heap.io_bytes_used()
    }

    pub fn error_span(&self) -> Option<hiko_syntax::span::Span> {
        let frame = self.frames.last()?;
        let chunk = self.chunk_for_checked(frame.proto_idx).ok()?;
        // A register frame stops on the failing instruction.
        #[cfg(feature = "register-vm")]
        if self.register_code.is_register(frame.proto_idx) {
            return chunk.span_at(self.register_code.src_ip(frame.proto_idx, frame.ip)?);
        }
        chunk.span_at(frame.ip.saturating_sub(1))
    }

    #[cold]
    #[inline(never)]
    fn unknown_proto_error(proto_idx: usize) -> RuntimeError {
        RuntimeError {
            message: format!("unknown function proto: {proto_idx}"),
        }
    }

    #[inline(always)]
    fn proto(&self, proto_idx: usize) -> Result<&FunctionProto, RuntimeError> {
        self.protos
            .get(proto_idx)
            .ok_or_else(|| Self::unknown_proto_error(proto_idx))
    }

    #[inline(always)]
    fn chunk_for_checked(&self, proto_idx: usize) -> Result<&Chunk, RuntimeError> {
        if proto_idx == usize::MAX {
            Ok(&self.main_chunk)
        } else {
            Ok(&self.proto(proto_idx)?.chunk)
        }
    }

    fn read_const_string(&self, proto_idx: usize, idx: usize) -> Result<&str, RuntimeError> {
        let chunk = self.chunk_for_checked(proto_idx)?;
        match chunk.constants.get(idx) {
            Some(Constant::String(s)) => Ok(s),
            Some(_) => Err(RuntimeError {
                message: format!("expected string constant at index {idx}"),
            }),
            None => Err(RuntimeError {
                message: format!("constant index out of bounds: {idx}"),
            }),
        }
    }
}

impl Drop for VM {
    fn drop(&mut self) {
        self.settle_fuel_entry();
        self.abandon_runtime_request();
        #[cfg(feature = "opcode-stats")]
        crate::opcode_stats::dump();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "builtin-filesystem")]
    use crate::builder::FilesystemPolicy;
    use crate::builder::VMBuilder;
    use hiko_compile::compiler::Compiler;
    use hiko_syntax::lexer::Lexer;
    use hiko_syntax::parser::Parser;
    #[cfg(any(feature = "builtin-exec", feature = "builtin-filesystem"))]
    use std::fs;
    #[cfg(any(feature = "builtin-exec", feature = "builtin-filesystem"))]
    use std::path::PathBuf;
    use std::sync::Mutex;
    #[cfg(any(feature = "builtin-exec", feature = "builtin-filesystem"))]
    use std::time::{SystemTime, UNIX_EPOCH};

    #[derive(Default)]
    struct CaptureOutputSink {
        text: Mutex<String>,
    }

    impl OutputSink for CaptureOutputSink {
        fn write(&self, text: &str) -> std::io::Result<()> {
            self.text
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push_str(text);
            Ok(())
        }
    }

    use crate::test_support::compile_native as compile_program;

    fn run(input: &str) -> VM {
        let mut vm = compile_vm(input);
        vm.run().expect("runtime error");
        vm
    }

    pub(super) fn trusted_vm(input: &str) -> VM {
        crate::builder::VMBuilder::new_with_host(
            compile_program(input),
            crate::extension::NativeHost::Trusted {
                max_live_calls: 1,
                max_calls: 10,
            },
        )
        .with_all()
        .build()
    }

    pub(super) fn compile_vm(input: &str) -> VM {
        VM::new(compile_program(input))
    }

    fn build_int_list(heap: &mut Heap, len: usize) -> Value {
        let mut list = Value::Heap(
            heap.alloc(HeapObject::Data {
                tag: TAG_NIL,
                fields: smallvec![],
            })
            .unwrap(),
        );

        for i in (0..len).rev() {
            list = Value::Heap(
                heap.alloc(HeapObject::Data {
                    tag: TAG_CONS,
                    fields: smallvec![Value::Int(i as i64), list],
                })
                .unwrap(),
            );
        }

        list
    }

    #[test]
    fn test_try_new_rejects_invalid_compiled_program() {
        let program = hiko_compile::chunk::CompiledProgram {
            main: Arc::new(hiko_compile::chunk::Chunk {
                code: vec![Op::Const as u8, 0, 0, Op::Halt as u8],
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 0,
            functions: Arc::from([]),
            effects: Arc::from([]),
            globals: Arc::from([]),
        };

        let err = match VM::try_new(program) {
            Ok(_) => panic!("invalid compiled program should be rejected"),
            Err(err) => err,
        };
        assert!(err.message().contains("constant index 0"));
    }

    #[test]
    fn test_invalid_compiled_program_fails_before_dispatch() {
        let program = hiko_compile::chunk::CompiledProgram {
            main: Arc::new(hiko_compile::chunk::Chunk {
                code: vec![Op::Const as u8, 0, 0, Op::Halt as u8],
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 0,
            functions: Arc::from([]),
            effects: Arc::from([]),
            globals: Arc::from([]),
        };

        let mut vm = VM::new(program);
        let err = vm.run().expect_err("invalid compiled program should fail");
        assert!(err.message.contains("program verification failed"));
        assert!(err.message.contains("constant index 0"));
    }

    #[test]
    fn test_dispatch_rejects_unknown_function_proto() {
        let mut vm = compile_vm("val _ = ()");
        vm.frames.push(CallFrame {
            proto_idx: 9999,
            ip: 0,
            base: 0,
            captures: Captures::Empty,
        });

        let err = vm
            .dispatch()
            .expect_err("invalid proto index should not panic");
        assert_eq!(err.message, "unknown function proto: 9999");
    }

    #[test]
    fn test_dispatch_rejects_out_of_bounds_local_without_panicking() {
        let program = hiko_compile::chunk::CompiledProgram {
            main: Arc::new(hiko_compile::chunk::Chunk {
                code: vec![Op::GetLocal as u8, 1, 0, Op::Halt as u8],
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 2,
            functions: Arc::from([]),
            effects: Arc::from([]),
            globals: Arc::from([]),
        };

        let mut vm = VM::new(program);
        let err = vm.run().expect_err("invalid local stack index should fail");
        assert!(err.message.contains("program verification failed"));
        assert!(err.message.contains("GetLocal"));

        // Without the verifier, dispatch still fails cleanly.
        vm.startup_error = None;
        let err = vm.run().expect_err("invalid local stack index should fail");
        assert_eq!(err.message, "GetLocal: stack index 1 out of bounds");
    }

    #[test]
    fn test_dispatch_make_cons_underflow_names_the_opcode_and_keeps_the_stack() {
        let program = hiko_compile::chunk::CompiledProgram {
            main: Arc::new(hiko_compile::chunk::Chunk {
                code: vec![Op::Unit as u8, Op::MakeCons as u8, Op::Halt as u8],
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 0,
            functions: Arc::from([]),
            effects: Arc::from([]),
            globals: Arc::from([]),
        };
        let mut vm = VM::new(program);
        // The verifier rejects this; check dispatch on its own.
        vm.startup_error = None;
        let err = vm.run().expect_err("MakeCons needs two values");
        assert_eq!(err.message, "MakeCons: stack underflow for arity 2");
        assert_eq!(vm.stack.len(), 1, "the stack is left as it was");
    }

    #[test]
    fn test_dispatch_rejects_set_local_of_its_own_operand_without_panicking() {
        // Found by fuzzing: `SetLocal0` with only its operand on the stack
        // passed the slot-count check, and dispatch indexed the stack after
        // popping that operand.
        let program = hiko_compile::chunk::CompiledProgram {
            main: Arc::new(hiko_compile::chunk::Chunk {
                code: vec![Op::Unit as u8, Op::SetLocal0 as u8, Op::Halt as u8],
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 1,
            functions: Arc::from([]),
            effects: Arc::from([]),
            globals: Arc::from([]),
        };

        let mut vm = VM::new(program);
        let err = vm
            .run()
            .expect_err("SetLocal of an absent slot should fail");
        assert!(err.message.contains("program verification failed"));
        assert!(err.message.contains("SetLocal0"));

        vm.startup_error = None;
        let err = vm
            .run()
            .expect_err("SetLocal of an absent slot should fail");
        assert_eq!(err.message, "SetLocal: stack index 0 out of bounds");
    }

    #[test]
    fn test_dispatch_rejects_out_of_bounds_field_without_panicking() {
        let program = hiko_compile::chunk::CompiledProgram {
            main: Arc::new(hiko_compile::chunk::Chunk {
                code: vec![
                    Op::MakeTuple as u8,
                    0,
                    Op::GetField as u8,
                    0,
                    Op::Halt as u8,
                ],
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 0,
            functions: Arc::from([]),
            effects: Arc::from([]),
            globals: Arc::from([]),
        };

        let mut vm = VM::new(program);
        let err = vm.run().expect_err("invalid field index should fail");
        assert_eq!(err.message, "GetField: field index 0 out of bounds");
    }

    #[cfg(any(feature = "builtin-exec", feature = "builtin-filesystem"))]
    fn temp_dir(name: &str) -> PathBuf {
        let unique = format!(
            "hiko-vm-{}-{}-{}",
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

    fn global_int(vm: &VM, name: &str) -> i64 {
        match vm
            .get_global(name)
            .unwrap_or_else(|| panic!("no global: {name}"))
        {
            Value::Int(n) => *n,
            v => panic!("expected Int for {name}, got {v:?}"),
        }
    }

    fn global_str(vm: &VM, name: &str) -> String {
        match vm
            .get_global(name)
            .unwrap_or_else(|| panic!("no global: {name}"))
        {
            Value::Heap(r) => match vm.heap.get(*r).unwrap() {
                HeapObject::String(s) => s.to_string(),
                v => panic!("expected String for {name}, got {v:?}"),
            },
            v => panic!("expected String for {name}, got {v:?}"),
        }
    }

    #[cfg(feature = "builtin-filesystem")]
    fn global_string_list(vm: &VM, name: &str) -> Vec<String> {
        let mut values = Vec::new();
        let outcome = *vm
            .get_global(name)
            .unwrap_or_else(|| panic!("no global: {name}"));

        let mut current = crate::builtins::test_helpers::success(outcome, &vm.heap);
        loop {
            match current {
                Value::Heap(r) => match vm.heap.get(r).unwrap() {
                    HeapObject::Data { tag, .. } if *tag == TAG_NIL => break,
                    HeapObject::Data { tag, fields } if *tag == TAG_CONS => {
                        match fields[0] {
                            Value::Heap(item_ref) => match vm.heap.get(item_ref).unwrap() {
                                HeapObject::String(s) => values.push(s.to_string()),
                                v => panic!("expected String item for {name}, got {v:?}"),
                            },
                            v => panic!("expected String item for {name}, got {v:?}"),
                        }
                        current = fields[1];
                    }
                    v => panic!("expected list for {name}, got {v:?}"),
                },
                v => panic!("expected list for {name}, got {v:?}"),
            }
        }

        values
    }

    fn global_bool(vm: &VM, name: &str) -> bool {
        match vm
            .get_global(name)
            .unwrap_or_else(|| panic!("no global: {name}"))
        {
            Value::Bool(b) => *b,
            v => panic!("expected Bool for {name}, got {v:?}"),
        }
    }

    #[test]
    fn test_int_arithmetic() {
        let vm = run("val x = 1 + 2 * 3");
        assert_eq!(global_int(&vm, "x"), 7);
    }

    #[test]
    fn test_val_binding() {
        let vm = run("val x = 42");
        assert_eq!(global_int(&vm, "x"), 42);
    }

    #[test]
    fn test_if_true() {
        let vm = run("val x = if true then 1 else 2");
        assert_eq!(global_int(&vm, "x"), 1);
    }

    #[test]
    fn test_if_false() {
        let vm = run("val x = if false then 1 else 2");
        assert_eq!(global_int(&vm, "x"), 2);
    }

    #[test]
    fn test_let_expr() {
        let vm = run("val x = let val a = 10 val b = 20 in a + b end");
        assert_eq!(global_int(&vm, "x"), 30);
    }

    #[test]
    fn test_simple_function() {
        let vm = run("fun f x = x + 1 val y = f 41");
        assert_eq!(global_int(&vm, "y"), 42);
    }

    #[test]
    fn test_fibonacci() {
        let vm = run("fun fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)
             val result = fib 30");
        assert_eq!(global_int(&vm, "result"), 832040);
    }

    #[test]
    fn test_parameter_shadowing_global_function_is_not_direct_called() {
        let vm = run("fun g x = x + 1
             fun h g = g 10
             val result = h (fn x => x * 2)");
        assert_eq!(global_int(&vm, "result"), 20);
    }

    #[test]
    fn test_redefined_recursive_function_calls_new_definition() {
        let vm = run("fun f x = 1
             fun f x = if x = 0 then 0 else f (x - 1)
             val result = f 5");
        assert_eq!(global_int(&vm, "result"), 0);
    }

    #[test]
    fn test_shadowed_global_keeps_binding_for_earlier_code() {
        let vm = run("val x = 1
             fun f () = x
             val x = 2
             val result = f () * 10 + x");
        assert_eq!(global_int(&vm, "result"), 12);
        assert_eq!(global_int(&vm, "x"), 2);
    }

    #[test]
    fn test_shadowing_global_with_another_type_is_sound() {
        // Before #116 `f` read the string at run time: "expected Int".
        let vm = run("val x = 1
             fun f () = x + 1
             val x = \"text\"
             val result = f ()");
        assert_eq!(global_int(&vm, "result"), 2);
    }

    #[test]
    fn test_val_rhs_and_rec_body_see_the_right_binding() {
        let vm = run("val n = 5
             val n = n + 1
             val rec down = fn k => if k = 0 then n else down (k - 1)
             val down = fn k => down k * 2
             val result = down 3");
        assert_eq!(global_int(&vm, "result"), 12);
    }

    #[test]
    fn test_rebinding_a_builtin_name_does_not_change_earlier_calls() {
        let vm = run("import __Builtin.Int
             fun f n = BuiltinInt.to_string n
             fun int_to_string (n : Int) = \"shadowed\"
             val a = f 7
             val b = int_to_string 7
             val result = if a = \"7\" andalso b = \"shadowed\" then 1 else 0");
        assert_eq!(global_int(&vm, "result"), 1);
    }

    #[test]
    fn test_global_function_rebound_by_val_is_not_direct_called() {
        let vm = run("fun g x = x + 1
             val g = fn x => x * 2
             val result = g 10");
        assert_eq!(global_int(&vm, "result"), 20);
    }

    #[test]
    fn test_case_as_binary_operand_reads_its_own_scrutinee() {
        let vm = run("datatype L = End | Link of Int
             fun g x = 1 + (case x of End => 0 | Link n => n)
             val result = g (Link 3)");
        assert_eq!(global_int(&vm, "result"), 4);
    }

    #[test]
    fn test_case_as_call_argument_reads_its_own_scrutinee() {
        let vm = run("datatype L = End | Link of Int
             fun id x = x
             val f = id
             fun g x = f (case x of End => 0 | Link n => n)
             val result = g (Link 7)");
        assert_eq!(global_int(&vm, "result"), 7);
    }

    #[test]
    fn test_case_and_let_nested_in_operands() {
        let vm = run("datatype L = End | Link of Int
             fun g x = (1, (case x of End => 0 | Link n => n), 3)
             val (a, b, c) = g (Link 5)
             fun h x = 10 + (let val y = x * 2 in y end)
             val d = h 4
             fun k x = 1 :: (case x of End => [] | Link n => [n])
             val e = case k (Link 9) of _ :: m :: _ => m | _ => 0");
        assert_eq!(global_int(&vm, "a"), 1);
        assert_eq!(global_int(&vm, "b"), 5);
        assert_eq!(global_int(&vm, "c"), 3);
        assert_eq!(global_int(&vm, "d"), 18);
        assert_eq!(global_int(&vm, "e"), 9);
    }

    #[test]
    fn test_local_recursive_fun() {
        let vm = run("fun count n = let
                 fun loop i acc = if i = 0 then acc else loop (i - 1) (acc + 1)
               in loop n 0 end
             val result = count 5");
        assert_eq!(global_int(&vm, "result"), 5);
    }

    /// A local tail-recursive loop runs in one frame. `iterations` is far
    /// above `DEFAULT_MAX_CALL_FRAMES`, so a non-tail call per iteration
    /// would fail with a stack overflow.
    fn assert_local_tail_loop_runs_in_constant_stack(iterations: i64) {
        assert!(iterations > DEFAULT_MAX_CALL_FRAMES as i64);
        let vm = run(&format!(
            "fun count n = let
                 fun loop i acc = if i = 0 then acc else loop (i - 1) (acc + 1)
               in loop n 0 end
             fun count_clausal n = let
                 fun loop (0, acc) = acc
                   | loop (i, acc) = loop (i - 1, acc + 1)
               in loop (n, 0) end
             val a = count {iterations}
             val b = count_clausal {iterations}"
        ));
        assert_eq!(global_int(&vm, "a"), iterations);
        assert_eq!(global_int(&vm, "b"), iterations);
        assert!(vm.frames.len() <= 1, "frames left: {}", vm.frames.len());
        assert_eq!(vm.stack.len(), 0);
    }

    #[test]
    fn test_local_tail_recursive_loop_runs_in_constant_stack() {
        assert_local_tail_loop_runs_in_constant_stack(200_000);
    }

    /// The 10,000,000-iteration case from the plan. Too slow for a debug
    /// build; run with `cargo test --release -p hiko-vm -- --ignored`.
    #[test]
    #[cfg_attr(debug_assertions, ignore)]
    fn test_local_tail_recursive_loop_ten_million_iterations() {
        assert_local_tail_loop_runs_in_constant_stack(10_000_000);
    }

    #[test]
    fn test_local_mutual_recursion() {
        let vm = run("fun parity n = let fun ev 0 = true | ev k = od (k - 1)
                                 and od 0 = false | od k = ev (k - 1)
                             in ev n end
             val a = parity 10
             val b = parity 7
             val c = let fun ev 0 = true | ev k = od (k - 1)
                         and od 0 = false | od k = ev (k - 1)
                     in od 3 end");
        assert!(global_bool(&vm, "a"));
        assert!(!global_bool(&vm, "b"));
        assert!(global_bool(&vm, "c"));
    }

    #[test]
    fn test_local_recursive_fun_captures_outer_variables_and_escapes() {
        let vm = run("fun make_sum step = let
                 val base = step * 100
                 fun go 0 = base
                   | go n = step + go (n - 1)
               in go end
             val f = make_sum 3
             val a = f 4
             val b = (make_sum 1) 0
             fun counter limit = let
                 fun tick i = if i >= limit then [] else i :: tick (i + 1)
                 and start () = tick 0
               in start end
             val c = case (counter 3) () of [_, _, x] => x | _ => 0
             val d = let val k = 7
                         fun add_k 0 acc = acc + k
                           | add_k n acc = add_k (n - 1) (acc + 1)
                     in add_k 2 0 end");
        assert_eq!(global_int(&vm, "a"), 312);
        assert_eq!(global_int(&vm, "b"), 100);
        assert_eq!(global_int(&vm, "c"), 2);
        assert_eq!(global_int(&vm, "d"), 9);
    }

    #[test]
    fn test_local_recursion_in_nested_and_local_scopes() {
        let vm = run("fun outer n = let
                 fun fact 0 = 1
                   | fact k = k * fact (k - 1)
                 fun sum_facts 0 = 0
                   | sum_facts k = let
                       fun twice 0 = 0
                         | twice j = 2 + twice (j - 1)
                     in fact k + twice 0 + sum_facts (k - 1) end
               in sum_facts n end
             val a = outer 4
             local
               fun len [] = 0
                 | len (_ :: xs) = 1 + len xs
             in
               val b = len [1, 2, 3]
             end
             val c = let val rec down = fn n => if n = 0 then 0 else down (n - 1) in down 5 end
             fun len xs = 99
             val d = let fun len [] = 0 | len (_ :: xs) = 1 + len xs in len [1, 2] end
             val e = len [1]");
        assert_eq!(global_int(&vm, "a"), 33);
        assert_eq!(global_int(&vm, "b"), 3);
        assert_eq!(global_int(&vm, "c"), 0);
        assert_eq!(global_int(&vm, "d"), 2);
        assert_eq!(global_int(&vm, "e"), 99);
    }

    #[test]
    fn test_local_recursive_group_survives_gc() {
        // About 200,000 allocations, far above the 1,024-allocation GC
        // threshold, so collections run while groups are created and used.
        let vm = run("fun build n = let
                 fun ev 0 = [] | ev k = k :: od (k - 1)
                 and od 0 = [] | od k = k :: ev (k - 1)
               in ev n end
             fun total 0 acc = acc
               | total n acc = total (n - 1) (acc + (case build 50 of x :: _ => x | [] => 0))
             val result = total 2000 0");
        assert_eq!(global_int(&vm, "result"), 100_000);
    }

    #[test]
    fn test_top_level_tuple_destructuring_does_not_grow_main_stack() {
        let mut source = String::new();
        for _ in 0..1000 {
            source.push_str("val (a, b) = (1, 2)\n");
        }
        source.push_str("val ((c, _), d) = ((3, 4), 5)\n");
        let vm = run(&source);
        assert_eq!(vm.stack.len(), 0, "destructuring left values on the stack");
        assert_eq!(global_int(&vm, "a"), 1);
        assert_eq!(global_int(&vm, "b"), 2);
        assert_eq!(global_int(&vm, "c"), 3);
        assert_eq!(global_int(&vm, "d"), 5);
    }

    #[test]
    fn test_tuple_destructuring_in_local_body_releases_private_locals() {
        // The private `x` is popped at the end of `local`; the tuple
        // temporary of the public binding must not sit above it.
        let vm = run("local val x = 10 in val (a, b) = (x, x + 1) end
             val c = a + b");
        assert_eq!(vm.stack.len(), 0);
        assert_eq!(global_int(&vm, "c"), 21);
    }

    #[test]
    fn test_case_and_let_as_resume_argument() {
        // The continuation occupies a stack slot while the argument is
        // compiled, so the argument's scrutinee or `let` binding must not
        // reuse that slot.
        let vm = run("effect Ask of Unit
             datatype Ab = A | B
             fun h x = handle (perform Ask ()) + 10
               with return v => v
                  | Ask _ k => resume k (case x of A => 1 | B => 2)
             val a = h A
             val b = h B
             val c = handle (perform Ask ()) + 100
               with return v => v
                  | Ask _ k => resume k (let val y = 5 in y * 2 end)");
        assert_eq!(global_int(&vm, "a"), 11);
        assert_eq!(global_int(&vm, "b"), 12);
        assert_eq!(global_int(&vm, "c"), 110);
    }

    #[test]
    fn test_case_fail_paths_with_and_without_temporaries() {
        // `Link 5` fails at the tag check (no temporaries) or at the nested
        // literal check (one temporary); both must reach the next clause.
        let vm = run("datatype L = End | Link of Int
             fun f x = case x of Link 5 => 1 | _ => 2
             val a = f End
             val b = f (Link 4)
             val c = f (Link 5)
             fun g p = case p of (Link 5, 1) => 1 | (_, n) => n + 10
             val d = g (End, 3)");
        assert_eq!(global_int(&vm, "a"), 2);
        assert_eq!(global_int(&vm, "b"), 2);
        assert_eq!(global_int(&vm, "c"), 1);
        assert_eq!(global_int(&vm, "d"), 13);
    }

    #[test]
    fn test_closure() {
        let vm = run("fun make_adder (n : Int) = fn x => n + x
             val add5 = make_adder 5
             val result = add5 10");
        assert_eq!(global_int(&vm, "result"), 15);
    }

    #[test]
    fn test_local_block_is_one_declaration_for_operators() {
        // The body of a `local` decides the `+` in its private part.
        let vm = run("local fun f x = x + x in val y = f 21 end");
        assert_eq!(global_int(&vm, "y"), 42);
        let tokens = Lexer::new("local fun f x = x + x in val y = 1 end", 0)
            .tokenize()
            .expect("lex error");
        let program = Parser::new(tokens).parse_program().expect("parse error");
        let Err(err) = Compiler::compile(program) else {
            panic!("an operator nothing decides must not compile");
        };
        assert!(
            format!("{err:?}").contains("cannot tell whether"),
            "{err:?}"
        );
    }

    #[test]
    fn test_higher_order() {
        let vm = run("fun twice f x = f (f x)
             val result = twice (fn x => x + 1) 0");
        assert_eq!(global_int(&vm, "result"), 2);
    }

    #[test]
    fn test_pipeline_operator() {
        let vm = run("fun inc x = x + 1
             fun double x = x * 2
             val result = 3 |> inc |> double");
        assert_eq!(global_int(&vm, "result"), 8);
    }

    #[test]
    fn test_tco_loop() {
        let vm = run("fun loop n = if n = 0 then 42 else loop (n - 1)
             val result = loop 100000");
        assert_eq!(global_int(&vm, "result"), 42);
    }

    #[test]
    fn test_string_templates_match_concatenation() {
        let vm = run(r#"val staging = "s3://b/stage" val hh = "07"
            val path = $"{staging}/hour={hh}"
            val same = path = staging ^ "/hour=" ^ hh
            val empty = $""
            val literal = $"x\x7B{{y}}\n"
            val braced = $"{{{hh}}}"
            val single = $"{hh}"
            fun shadow hh = $"<{hh}>"
            val shadowed = shadow "in""#);
        assert!(global_bool(&vm, "same"));
        for (name, expected) in [
            ("path", "s3://b/stage/hour=07"),
            ("empty", ""),
            ("literal", "x{{y}\n"),
            ("braced", "{07}"),
            ("single", "07"),
            ("shadowed", "<in>"),
        ] {
            assert_eq!(global_str(&vm, name), expected, "{name}");
        }

        let vm = run(&format!(
            r#"val a = "ab" val s = $"{}""#,
            "{a}.".repeat(200)
        ));
        assert_eq!(global_str(&vm, "s"), "ab.".repeat(200));
    }

    #[test]
    fn test_string_equality() {
        let vm = run(r#"val a = "hello" = "hello" val b = "hello" = "world""#);
        assert!(global_bool(&vm, "a"));
        assert!(!global_bool(&vm, "b"));
    }

    #[test]
    fn test_values_equal_handles_deep_lists_iteratively() {
        let mut heap = Heap::new();
        let left = build_int_list(&mut heap, 50_000);
        let right = build_int_list(&mut heap, 50_000);

        assert!(values_equal(left, right, &heap));
    }

    fn builtin_answer(_args: &[Value], _heap: &mut Heap) -> Result<Value, String> {
        Ok(Value::Int(42))
    }

    #[test]
    fn only_constrained_core_results_need_integer_guards() {
        for (name, _) in crate::builtins::builtin_entries() {
            let guard = match BuiltinKind::of(name) {
                BuiltinKind::Checked(domain) => Some(domain),
                BuiltinKind::Native(_) => panic!("core builtin {name} requires native admission"),
                _ => None,
            };
            assert_eq!(
                guard,
                hiko_builtin_meta::builtin_result_domain(name),
                "{name}"
            );
        }
        assert_eq!(BuiltinKind::of("natural_to_int"), BuiltinKind::Plain);
    }

    #[test]
    fn test_register_builtin_owned_keeps_owned_name_and_clones_to_child() {
        let mut vm = trusted_vm("val x = 0");
        let name = "dynamic_builtin_answer".to_string();

        vm.register_builtin_owned(name.clone(), builtin_answer)
            .unwrap();

        let builtin_id = vm.builtins.by_name[name.as_str()] as usize;
        assert_eq!(vm.builtins.entries[builtin_id].name.as_ref(), name);

        // The child shares the parent's table instead of copying it.
        let child = vm.create_child();
        assert!(Arc::ptr_eq(&vm.builtins, &child.builtins));
    }

    #[test]
    fn test_option() {
        let vm = run("datatype Option(a) = None | Some of a
             val x = case Some 42 of None => 0 | Some n => n");
        assert_eq!(global_int(&vm, "x"), 42);
    }

    #[test]
    fn test_list_map() {
        let vm = run("fun map f xs = case xs of
                [] => []
              | x :: xs => f x :: map f xs
             fun length xs = case xs of [] => 0 | _ :: xs => 1 + length xs
             val result = length (map (fn x => x * 2) [1, 2, 3])");
        assert_eq!(global_int(&vm, "result"), 3);
    }

    #[test]
    fn test_gc_runs() {
        // Use a tail-recursive builder to avoid stack overflow, then count with accumulator
        let vm = run(
            "fun make_list_acc n acc = if n = 0 then acc else make_list_acc (n - 1) (n :: acc)
             fun length_acc xs acc = case xs of [] => acc | _ :: rest => length_acc rest (acc + 1)
             val result = length_acc (make_list_acc 5000 []) 0",
        );
        assert_eq!(global_int(&vm, "result"), 5000);
        assert!(vm.heap_live_count() < 15000); // GC should have collected intermediate values
    }

    #[test]
    fn test_boundary_gc_runs_before_async_suspend() {
        let program = compile_program(
            "import __Builtin.Time
             fun churn n = if n = 0 then () else let val _ = (n, n) in churn (n - 1) end
             val _ = churn 600
             val _ = BuiltinTime.sleep 1",
        );
        let mut vm = VMBuilder::new(program).with_core().build();
        vm.set_async_io(true);

        match vm.run_slice(1_000_000) {
            RunResult::Io(crate::io_backend::IoRequest::Sleep(_)) => {}
            other => panic!("expected async sleep boundary, got {other:?}"),
        }

        let live = vm.heap_live_count();
        assert!(
            live < 100,
            "boundary GC should reclaim request-local garbage before suspend, live={live}"
        );
    }

    #[test]
    fn test_request_cancellation_causes_next_slice_to_cancel() {
        let program = compile_program(
            "fun loop n = if n = 0 then () else loop (n - 1)
             val _ = loop 10000",
        );
        let mut vm = VM::new(program);

        vm.request_cancellation();

        assert!(matches!(vm.run_slice(100), RunResult::Cancelled));
    }

    // ── Effect handler tests ─────────────────────────────────────────

    #[test]
    fn test_effect_handle_no_perform() {
        // Body returns normally, goes through return clause
        let vm = run("effect Ask of Unit
             val result = handle 42 with return x => x + 1");
        assert_eq!(global_int(&vm, "result"), 43);
    }

    #[test]
    fn test_effect_perform_simple() {
        // Perform an effect, handler returns a value without resuming
        let vm = run("effect Ask of Unit
             val result = handle perform Ask ()
               with return x => x
                  | Ask _ k => 99");
        assert_eq!(global_int(&vm, "result"), 99);
    }

    #[test]
    fn test_effect_perform_with_resume() {
        // Perform + resume: the continuation returns the resumed value
        let vm = run("effect Ask of Unit
             val result = handle 1 + perform Ask ()
               with return x => x
                  | Ask _ k => resume k 41");
        assert_eq!(global_int(&vm, "result"), 42);
    }

    #[test]
    fn test_effect_perform_payload() {
        // Effect carries a payload
        let vm = run("effect Double of Int
             val result = handle perform Double 21
               with return x => x
                  | Double n k => resume k (n * 2)");
        assert_eq!(global_int(&vm, "result"), 42);
    }

    #[test]
    fn test_effect_resume_direct_in_function() {
        // resume k v directly in a handler clause inside a function —
        // this was crashing due to stack corruption before the fix.
        let vm = run("effect Fetch of String\n\
             fun with_mock f =\n\
               handle f ()\n\
               with return x => x\n\
                  | Fetch url k => resume k (\"got:\" ^ url)\n\
             fun program () = perform Fetch \"test\"\n\
             val result = with_mock program");
        assert_eq!(global_str(&vm, "result"), "got:test");
    }

    #[test]
    fn test_effect_provider_handles_every_request() {
        // A provider stays installed, so it answers every perform in the body.
        let vm = run("effect Ask of Int\n\
             fun with_handler f =\n\
               handle f ()\n\
               with return x => x\n\
                  | Ask n k => resume k (n * 10)\n\
             fun program () =\n\
               let val a = perform Ask 1\n\
                   val b = perform Ask 2\n\
                   val c = perform Ask 3\n\
               in a + b + c end\n\
             val result = with_handler program");
        assert_eq!(global_int(&vm, "result"), 60); // 10 + 20 + 30
    }

    #[test]
    fn test_effect_no_resume() {
        // Handler does not resume, so it aborts the computation
        let vm = run("effect Abort of Int
             fun f () = let val _ = perform Abort 42 in 0 end
             val result = handle f ()
               with return x => x
                  | Abort n _ => n");
        assert_eq!(global_int(&vm, "result"), 42);
    }

    #[test]
    fn test_unhandled_effect_is_controlled_runtime_error() {
        let mut vm = compile_vm("effect Fail of String val result = perform Fail \"boom\"");
        let err = vm.run().expect_err("unhandled effect should fail");
        assert!(
            err.message.contains("unhandled effect"),
            "got: {}",
            err.message
        );
    }

    #[test]
    fn test_set_local_out_of_range_is_runtime_error_without_verifier() {
        use hiko_compile::chunk::Chunk;
        let programs = [
            vec![Op::Unit as u8, Op::SetLocal as u8, 5, 0, Op::Halt as u8],
            vec![
                Op::Unit as u8,
                Op::SetLocal as u8,
                0xff,
                0xff,
                Op::Halt as u8,
            ],
            vec![Op::Unit as u8, Op::SetLocal3 as u8, Op::Halt as u8],
        ];
        for code in programs {
            let program = hiko_compile::chunk::CompiledProgram {
                main: Arc::new(Chunk {
                    code: code.clone(),
                    constants: Vec::new(),
                    spans: Vec::new(),
                }),
                main_n_locals: 0,
                functions: Arc::from([]),
                effects: Arc::from([]),
                globals: Arc::from([]),
            };
            assert!(
                verify_program(&program).is_err(),
                "{code:?} should fail verification"
            );
            // Skip the verifier to exercise the VM's own bounds check.
            let mut vm = VM::from_loaded(program, None, Loaded::default());
            let err = vm.run().expect_err("out-of-range SetLocal should fail");
            assert!(
                err.message.contains("SetLocal") && err.message.contains("out of bounds"),
                "{code:?}: {}",
                err.message
            );
        }
    }

    #[test]
    fn test_perform_rejects_handler_from_returned_frame_without_panicking() {
        // Hand-written bytecode that returns from a function without removing
        // its handler passes the verifier. A later perform must fail cleanly.
        use hiko_compile::chunk::{Chunk, EffectMeta};
        let function = FunctionProto {
            name: None,
            arity: 0,
            n_captures: 0,
            n_locals: 0,
            chunk: Chunk {
                code: vec![
                    Op::InstallHandler as u8,
                    1,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    Op::Unit as u8,
                    Op::Return as u8,
                ],
                constants: Vec::new(),
                spans: Vec::new(),
            },
        };
        let program = hiko_compile::chunk::CompiledProgram {
            main: Arc::new(Chunk {
                code: vec![
                    Op::CallDirect as u8,
                    0,
                    0,
                    Op::Pop as u8,
                    Op::Unit as u8,
                    Op::Perform as u8,
                    0,
                    0,
                    Op::Halt as u8,
                ],
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 0,
            functions: Arc::from([function]),
            effects: Arc::from([EffectMeta {
                name: "Test".into(),
                tag: 0,
            }]),
            globals: Arc::from([]),
        };
        let mut vm = VM::try_new(program).expect("program should verify");
        let err = vm.run().expect_err("stale handler should fail");
        assert!(err.message.contains("perform"), "got: {}", err.message);
    }

    #[test]
    fn test_compare_and_branch_takes_both_branches() {
        let vm = run(
            "fun c (a : Int, b) = (if a < b then 1 else 0) + (if a > b then 2 else 0)
                + (if a <= b then 4 else 0) + (if a >= b then 8 else 0)
                + (if a = b then 16 else 0) + (if a <> b then 32 else 0)
             val lt = c (1, 2)
             val eq = c (2, 2)
             val gt = c (3, 2)
             fun s x = case x of \"a\" => 1 | \"b\" => 2 | _ => 3
             val strings = s \"a\" * 100 + s \"b\" * 10 + s \"c\"
             fun n x = case x of 0 => 1 | 1 => 2 | _ => 3
             val ints = n 0 * 100 + n 1 * 10 + n 7
             val tuples = (if (1, \"a\") = (1, \"a\") then 1 else 0)
                + (if (1, \"a\") <> (1, \"b\") then 2 else 0)
             val chained = if 1 < 2 andalso 2 < 3 andalso not (3 < 2) then 1 else 0",
        );
        let int = |name: &str| match vm.get_global(name) {
            Some(Value::Int(n)) => *n,
            other => panic!("{name}: {other:?}"),
        };
        assert_eq!(int("lt"), 1 + 4 + 32);
        assert_eq!(int("eq"), 4 + 8 + 16);
        assert_eq!(int("gt"), 2 + 8 + 32);
        assert_eq!(int("strings"), 123);
        assert_eq!(int("ints"), 123);
        assert_eq!(int("tuples"), 3);
        assert_eq!(int("chained"), 1);
    }

    #[test]
    fn test_jump_if_not_tag_on_non_data_fails_without_panicking() {
        use hiko_compile::chunk::Chunk;
        let program = hiko_compile::chunk::CompiledProgram {
            main: Arc::new(Chunk {
                code: vec![
                    Op::Unit as u8,
                    Op::JumpIfNotTag as u8,
                    0,
                    0,
                    0,
                    0,
                    Op::Unit as u8,
                    Op::Halt as u8,
                ],
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 0,
            functions: Arc::from([]),
            effects: Arc::from([]),
            globals: Arc::from([]),
        };
        let mut vm = VM::try_new(program).expect("program should verify");
        let err = vm.run().expect_err("unit is not a data value");
        assert_eq!(err.message, "JumpIfNotTag: expected data value");
    }

    #[test]
    fn test_builtin_call_with_wrong_arity_fails_without_panicking() {
        use hiko_compile::chunk::Chunk;
        for arity in [0u8, 2] {
            let mut code = vec![Op::GetGlobal as u8, 0, 0];
            code.extend(std::iter::repeat_n(Op::Unit as u8, arity as usize));
            code.extend([Op::Call as u8, arity, Op::Halt as u8]);
            let program = hiko_compile::chunk::CompiledProgram {
                main: Arc::new(Chunk {
                    code,
                    constants: vec![Constant::String("abs_int".into())],
                    spans: Vec::new(),
                }),
                main_n_locals: 0,
                functions: Arc::from([]),
                effects: Arc::from([]),
                globals: Arc::from([Arc::from("abs_int")]),
            };
            let mut vm = VM::try_new(program).expect("program should verify");
            let err = vm.run().expect_err("wrong builtin arity should fail");
            assert!(
                err.message.contains("arg"),
                "arity {arity}: {}",
                err.message
            );
        }
    }

    #[test]
    fn test_effect_nested_handlers() {
        // Nested handle blocks with different effects
        let vm = run("effect A of Unit
             effect B of Unit
             val result = handle
               handle 1 + perform A () + perform B ()
               with return x => x
                  | A _ k => resume k 10
             with return x => x
                | B _ k => resume k 100");
        assert_eq!(global_int(&vm, "result"), 111);
    }

    #[test]
    fn test_effect_code_after_handle_runs_once() {
        // Code after a non-tail handle in the same frame runs exactly once.
        let vm = run("effect Ask of Unit
             fun fb () = (handle (perform Ask () + 1)
               with return x => x | Ask _ k => resume k 10) + 1000
             val in_fn = fb ()
             val top = (handle (perform Ask () + 1)
               with return x => x | Ask _ k => resume k 10) + 1000
             fun fc y = let val a = y + 1
               in (handle (perform Ask () + a)
                   with return x => x * 2 | Ask _ k => resume k 10) + a end
             val with_locals = fc 1");
        assert_eq!(global_int(&vm, "in_fn"), 1011);
        assert_eq!(global_int(&vm, "top"), 1011);
        // (10 + 2) * 2 + 2
        assert_eq!(global_int(&vm, "with_locals"), 26);
    }

    #[test]
    fn test_perform_payload_survives_gc() {
        // Perform pops the payload before the clause runs. A GC forced in
        // between must still treat the payload as live, or the clause sees a
        // freed (and possibly reused) heap slot.
        let src = "import __Builtin.Int
             effect Ask of String
             fun f () = perform Ask (BuiltinInt.to_string 12345)
             val result = handle f ()
               with return x => x | Ask s k => s";
        for max in 1..64 {
            let mut vm = compile_vm(src);
            vm.set_max_heap(max);
            match vm.run() {
                Ok(()) => assert_eq!(global_str(&vm, "result"), "12345", "max_heap={max}"),
                Err(err) => assert!(
                    err.is_heap_limit(),
                    "max_heap={max}: unexpected error: {}",
                    err.message
                ),
            }
        }
    }

    /// A call with a written-out tuple to a function that takes a tuple
    /// passes the components as arguments: no tuple is built.
    #[test]
    fn test_flat_tuple_call_allocates_nothing() {
        let count = |n: i64| {
            let vm = run(&format!(
                "fun loop (i, acc) = if i = 0 then acc else loop (i - 1, acc + 1)
                 val result = loop ({n}, 0)"
            ));
            assert_eq!(global_int(&vm, "result"), n);
            vm.heap.count_objects(|_| true)
        };
        assert_eq!(count(1000), count(10));
    }

    /// The same function still works with a tuple value, as a value, with
    /// several clauses, and when a later binding shadows it.
    #[test]
    fn test_flat_tuple_function_other_calls() {
        let vm = run("fun add (a : Int, b) = a + b
             val pair = (1, 2)
             val from_value = add pair
             val f = add
             val through_value = f (3, 4)
             fun apply (g, x) = g x
             val passed = apply (add, (5, 6))
             fun pick (0, y) = y
               | pick (x, _) = x * 10
             val first = pick (0, 7)
             val second = pick (3, 7)
             val before = add (1, 1)
             val add = fn (a : Int, b) => a * b
             val after = add (2, 5)");
        for (name, expected) in [
            ("from_value", 3),
            ("through_value", 7),
            ("passed", 11),
            ("first", 7),
            ("second", 30),
            ("before", 2),
            ("after", 10),
        ] {
            assert_eq!(global_int(&vm, name), expected, "{name}");
        }
    }

    /// Local recursive functions calling themselves (`CallSelf`) keep their
    /// captures, in tail and non-tail position, and a parameter or local
    /// with the same name is called normally.
    #[test]
    fn test_local_self_calls() {
        let vm = run("fun sum_to n =
               let fun go (i, acc) = if i > n then acc else go (i + 1, acc + i)
               in go (1, 0) end
             fun depth n =
               let fun d k = if k = 0 then 0 else 1 + d (k - 1)
               in d n end
             fun shadowed n =
               let fun go go = go n
               in go (fn x => x * 2) end
             fun rebound n =
               let fun go k = let val go = fn x => x + 100 in go k end
               in go n end
             val a = sum_to 100000
             val b = depth 5000
             val c = shadowed 21
             val d = rebound 1");
        for (name, expected) in [("a", 5000050000), ("b", 5000), ("c", 42), ("d", 101)] {
            assert_eq!(global_int(&vm, name), expected, "{name}");
        }
    }

    #[test]
    fn test_provider_allocates_nothing_per_request() {
        // Going from 10 to 1,000 requests to one provider adds as many heap
        // objects as the same loop without `perform` (the curried calls
        // allocate partial applications). The programs are small enough that
        // no collection runs.
        let count = |requests: i64, step: &str| {
            let vm = run(&format!(
                "effect Ask of Int
                 fun loop i (acc : Int) = if i = 0 then acc else loop (i - 1) (acc + {step})
                 val result = handle loop {requests} 0 with return x => x | Ask n k => resume k n"
            ));
            assert_eq!(global_int(&vm, "result"), requests);
            vm.heap.count_objects(|_| true)
        };
        let with_perform = count(1000, "perform Ask 1") - count(10, "perform Ask 1");
        let without = count(1000, "1") - count(10, "1");
        assert_eq!(with_perform, without);
    }

    #[test]
    fn test_abortive_clause_early_exit_from_deep_recursion() {
        let vm = run("effect Fail of Int
             fun dive n = if n = 0 then perform Fail 7 else 1 + dive (n - 1)
             fun tail_handle d = handle dive d with return x => x | Fail n _ => n
             fun non_tail a d =
               let val r = handle dive d with return x => x | Fail n _ => n * 2
               in a + r end
             val t1 = tail_handle 10000
             val t2 = tail_handle 10000
             val nt = non_tail 100 10000
             val top = 1 + (handle dive 10000 with return x => x | Fail n _ => n)");
        assert_eq!(global_int(&vm, "t1"), 7);
        assert_eq!(global_int(&vm, "t2"), 7);
        assert_eq!(global_int(&vm, "nt"), 114);
        assert_eq!(global_int(&vm, "top"), 8);
        assert!(vm.handlers.is_empty());
    }

    #[test]
    fn test_nested_handlers_inner_resumes_outer_aborts() {
        let vm = run("effect Ask of Int
             effect Fail of Int
             fun body () =
               let val a = perform Ask 1
                   val _ = perform Fail (a + 5)
               in 1000 end
             val result = handle
               (handle body () with return x => x | Ask n k => resume k (n * 10))
             with return x => x | Fail n _ => n * 2
             val after = handle perform Ask 2 with return x => x | Ask n k => resume k (n + 1)");
        assert_eq!(global_int(&vm, "result"), 30);
        assert_eq!(global_int(&vm, "after"), 3);
        assert!(vm.handlers.is_empty());
    }

    #[test]
    fn test_nested_handlers_inner_aborts_outer_resumes() {
        // The inner handle aborts with 105, then the outer clause answers
        // the Ask in the enclosing expression with 10.
        let vm = run("effect Ask of Int
             effect Fail of Int
             val result = handle
               (handle 1 + perform Fail 5 with return x => x | Fail n _ => n + 100)
                 + perform Ask 1
             with return x => x | Ask n k => resume k (n * 10)");
        assert_eq!(global_int(&vm, "result"), 115);
        assert!(vm.handlers.is_empty());
    }

    #[test]
    fn test_abort_to_handler_installed_after_provider_returns() {
        // The outer clause answers Ask. The body then installs an inner
        // handler and aborts to it.
        let vm = run("effect Ask of Int
             effect Fail of Int
             fun body () =
               let val a = perform Ask 1
               in 1 + (handle 1 + perform Fail a with return x => x | Fail n _ => n + 100) end
             val result = handle body ()
             with return x => x | Ask n k => resume k (n * 10 + 1000)");
        assert_eq!(global_int(&vm, "result"), 1111);
        assert!(vm.handlers.is_empty());
    }

    #[test]
    fn test_abort_from_inside_provider_clause() {
        // The inner provider's clause performs Fail, which aborts to the
        // outer handler. The handlers hidden while the clause ran are
        // discarded with it, and later handles work normally.
        let vm = run("effect Ask of Int
             effect Fail of Int
             fun body () =
               let val a = perform Ask 1
               in a + 1000 end
             val result = handle
               (handle body () with return x => x | Ask n k => resume k (perform Fail (n + 2)))
             with return x => x | Fail n _ => n
             val after = handle (perform Ask 4) + 1
               with return x => x | Ask n k => resume k (n * 3)");
        assert_eq!(global_int(&vm, "result"), 3);
        assert_eq!(global_int(&vm, "after"), 13);
        assert!(vm.handlers.is_empty());
        assert!(vm.hidden_handlers.is_empty());
    }

    #[test]
    fn test_provider_clause_runs_outside_its_handler() {
        // While a provider clause runs, its own handler is hidden: a perform
        // of the same effect inside the clause reaches the outer handler.
        let vm = run("effect Ask of Int
             val result = handle
               (handle perform Ask 1
                with return x => x | Ask n k => resume k (perform Ask (n + 1) * 10))
             with return x => x | Ask n k => resume k (n + 100)");
        assert_eq!(global_int(&vm, "result"), 1020);
        assert!(vm.handlers.is_empty());
        assert!(vm.hidden_handlers.is_empty());
    }

    #[test]
    fn test_provider_clause_reads_locals_of_the_handling_function() {
        let vm = run("effect Ask of Unit
             fun with_limit limit f = handle f () with return x => x | Ask _ k => resume k limit
             val result = with_limit 7 (fn () => perform Ask () + perform Ask ())");
        assert_eq!(global_int(&vm, "result"), 14);
    }

    #[test]
    fn test_provider_clause_survives_gc() {
        // The clause closure and the string it captures must stay alive
        // while the handler is installed, under constant collection.
        let src = "import __Builtin.Int
             effect Ask of Unit
             fun with_name name f = handle f () with return x => x | Ask _ k => resume k (name ^ \"!\")
             fun body () =
               let val a = perform Ask ()
                   val junk = BuiltinInt.to_string 999
                   val b = perform Ask ()
               in a ^ b end
             val result = with_name (BuiltinInt.to_string 12345) body";
        let mut completed = false;
        for max in 1..96 {
            let mut vm = compile_vm(src);
            vm.set_max_heap(max);
            match vm.run() {
                Ok(()) => {
                    completed = true;
                    assert_eq!(global_str(&vm, "result"), "12345!12345!", "max_heap={max}");
                }
                Err(err) => assert!(
                    err.is_heap_limit(),
                    "max_heap={max}: unexpected error: {}",
                    err.message
                ),
            }
        }
        assert!(completed, "no object limit let the program finish");
    }

    #[test]
    fn test_abortive_clause_survives_gc_at_perform() {
        // Low object limits force a collection on nearly every allocation:
        // just before Perform (the payload) and in the clause (the concat).
        // The payload must stay rooted while the stack is unwound.
        let src = "import __Builtin.Int
             effect Fail of String
             fun dive n =
               if n = 0 then perform Fail (BuiltinInt.to_string 12345)
               else let val s = BuiltinInt.to_string n in dive (n - 1) end
             val result = handle dive 20
               with return x => x | Fail s _ => s ^ \"!\"";
        let mut completed = false;
        for max in 1..96 {
            let mut vm = compile_vm(src);
            vm.set_max_heap(max);
            match vm.run() {
                Ok(()) => {
                    completed = true;
                    assert_eq!(global_str(&vm, "result"), "12345!", "max_heap={max}");
                }
                Err(err) => assert!(
                    err.is_heap_limit(),
                    "max_heap={max}: unexpected error: {}",
                    err.message
                ),
            }
        }
        assert!(completed, "no object limit let the program finish");
    }

    #[test]
    fn test_abortive_clause_charges_fuel() {
        // An endless loop of aborting performs must still run out of fuel.
        let mut vm = compile_vm(
            "effect Fail of Int
             fun loop i =
               let val r = handle perform Fail i with return x => x | Fail n _ => n
               in loop (r + 1) end
             val _ = loop 0",
        );
        vm.set_fuel(10_000);
        let err = vm.run().expect_err("loop should exhaust fuel");
        assert!(
            err.message.contains("fuel exhausted"),
            "got: {}",
            err.message
        );
    }

    #[test]
    fn test_provider_keeps_inner_abortive_handler() {
        // #112: `Fail` is handled inside the handler that answers `Ask`;
        // after the provider returns, the inner handler is still installed.
        let vm = run("effect Ask of Int
             effect Fail of Int
             fun body () = let val a = perform Ask 1 val _ = perform Fail (a + 5) in 1000 end
             val result = handle
               1 + (handle body () with return x => x | Fail n _ => n + 100)
             with return x => x | Ask n k => resume k (n * 10)");
        assert_eq!(global_int(&vm, "result"), 116);
    }

    #[test]
    fn test_provider_keeps_two_inner_providers() {
        let vm = run("effect Ask of Int
             effect A of Int
             effect B of Int
             fun body () =
               let val x = perform Ask 1 val a = perform A x val b = perform B a in a + b end
             val result = handle
               (handle
                  (handle body () with return x => x | B n k => resume k (n * 100))
                with return x => x | A n k => resume k (n + 1))
             with return x => x | Ask n k => resume k (n * 10)");
        assert_eq!(global_int(&vm, "result"), 11 + 1100);
    }

    #[test]
    fn test_provider_loop_runs_in_constant_stack() {
        // #29: each request returns to the perform site, so a million
        // requests stay far below the call-frame limit.
        let vm = run("effect Ask of Int\n\
             fun loop n (acc : Int) =\n\
               if n = 0 then acc\n\
               else let val x = perform Ask n\n\
                    in loop (n - 1) (acc + x) end\n\
             fun run_effect f =\n\
               handle f ()\n\
               with return x => x\n\
                  | Ask n k => resume k 1\n\
             val result = run_effect (fn () => loop 1000000 0)");
        assert_eq!(global_int(&vm, "result"), 1_000_000);
    }

    #[test]
    fn test_effect_resume_non_tail_pending_application() {
        // A perform inside a larger expression must restore the pending
        // application state exactly; this used to corrupt the callee slot.
        let vm = run("effect Ask of Int\n\
             fun loop n (acc : Int) =\n\
               if n = 0 then acc\n\
               else step n acc\n\
             and step n acc =\n\
               loop (n - 1) (acc + perform Ask n)\n\
             fun run_effect f =\n\
               handle f ()\n\
               with return x => x\n\
                  | Ask n k => resume k n\n\
             val result = run_effect (fn () => loop 500 0)");
        assert_eq!(global_int(&vm, "result"), 125250);
    }

    #[test]
    fn test_capture_value_rejects_out_of_bounds_local_index() {
        let mut vm = compile_vm("val _ = ()");
        vm.stack.push(Value::Unit);
        vm.frames.push(CallFrame {
            proto_idx: usize::MAX,
            ip: 0,
            base: 0,
            captures: Captures::Empty,
        });

        let err = vm.capture_value(0, true, 1).unwrap_err();
        assert_eq!(
            err.message,
            "MakeClosure: local capture index 1 out of bounds"
        );
    }

    #[test]
    fn test_install_handler_rejects_excessive_nesting() {
        let program = hiko_compile::chunk::CompiledProgram {
            main: Arc::new(hiko_compile::chunk::Chunk {
                code: vec![Op::InstallHandler as u8, 0, 0, Op::Halt as u8],
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 0,
            functions: Arc::from([]),
            effects: Arc::from([]),
            globals: Arc::from([]),
        };
        let mut vm = VM::new(program);
        for _ in 0..DEFAULT_MAX_HANDLER_FRAMES {
            vm.handlers.push(HandlerFrame {
                call_frame_idx: 0,
                stack_base: 0,
                clauses: Vec::new(),
                proto_idx: usize::MAX,
                captures: Captures::Empty,
            });
        }

        let err = vm.run().unwrap_err();
        assert_eq!(err.message, "too many installed effect handlers");
    }

    #[test]
    fn test_heap_limit_returns_runtime_error() {
        let mut vm = compile_vm("val pair = (1, 2)");
        vm.set_max_heap(0);

        let err = vm.run().unwrap_err();
        assert!(err.is_heap_limit());
        assert_eq!(err.message, "heap limit exceeded: 0 objects (max 0)");
    }

    #[test]
    fn test_heap_limit_collects_before_failing() {
        let mut vm = compile_vm(
            "fun churn n =
               if n = 0 then 42
               else let val _ = (n, n)
                    in churn (n - 1) end
             val result = churn 200",
        );
        vm.set_max_heap(32);

        vm.run()
            .expect("unreachable tuples should be collected before heap limit failure");
        assert_eq!(global_int(&vm, "result"), 42);
        assert!(vm.heap_live_count() <= 32);
    }

    #[test]
    fn test_memory_limit_returns_runtime_error() {
        let mut vm = compile_vm("val pair = (1, 2)");
        vm.set_max_memory_bytes(0);

        let err = vm.run().unwrap_err();
        assert!(err.message.starts_with("memory limit exceeded:"));
    }

    #[test]
    fn test_create_child_shares_compiled_program() {
        let vm = compile_vm("fun id x = x\nval _ = id 1");
        let child = vm.create_child();

        assert!(Arc::ptr_eq(&vm.main_chunk, &child.main_chunk));
        assert!(Arc::ptr_eq(&vm.protos, &child.protos));
        assert!(Arc::ptr_eq(&vm.effect_metadata, &child.effect_metadata));
    }

    #[test]
    fn test_create_child_inherits_persistent_fuel_not_slice_fuel() {
        let mut vm = compile_vm("val x = 1");
        vm.set_fuel(42);
        let child = {
            let entry = FuelEntry::new(&mut vm, Some(3)).unwrap();
            entry.vm.create_child()
        };

        assert!(child.fuel_remaining.is_none());
        assert!(child.fuel_entry.is_none());
        assert!(Arc::ptr_eq(
            vm.fuel_budget.as_ref().unwrap(),
            child.fuel_budget.as_ref().unwrap()
        ));
    }

    #[test]
    fn test_live_child_heaps_count_against_the_tree_memory_budget() {
        let mut vm = compile_vm("val x = 1");
        vm.set_max_memory_bytes(vm.heap.live_bytes() + 1_000);
        let budget = vm.heap.memory_budget().unwrap().clone();
        let used_by_parent = budget.used();

        let mut child = vm.create_child();
        child
            .heap
            .alloc(HeapObject::String("x".repeat(600).into()))
            .unwrap();
        assert!(budget.used() >= used_by_parent + 600);
        let err = vm
            .heap
            .alloc(HeapObject::String("y".repeat(600).into()))
            .unwrap_err();
        assert!(err.to_string().contains("memory limit exceeded"), "{err}");

        drop(child);
        assert_eq!(budget.used(), used_by_parent);
        vm.heap
            .alloc(HeapObject::String("y".repeat(600).into()))
            .unwrap();
    }

    #[test]
    fn test_create_child_shares_host_work_and_host_resource_limits() {
        let mut vm = compile_vm("val x = 1");
        vm.set_max_host_work(100);
        vm.heap.charge_host_work(30).unwrap();
        vm.set_max_host_resources(4);
        vm.set_host_resource_limits(HashMap::from([("other".to_string(), 1)]));

        let mut child = vm.create_child();
        child.heap.charge_host_work(60).unwrap();
        let err = vm.heap.charge_host_work(20).unwrap_err();
        assert!(err.contains("used 90 limit 100"), "{err}");

        assert_eq!(child.heap.max_host_work(), Some(100));
        assert_eq!(child.heap.max_host_resources(), Some(4));
        assert_eq!(child.heap.host_resource_limits().get("other"), Some(&1));

        // Host resources are counted for the tree: three in the child and
        // one in the parent use up the limit of four.
        for _ in 0..3 {
            child
                .heap
                .alloc_host_resource(crate::value::HostResource::Unsupported)
                .unwrap();
        }
        vm.heap
            .alloc_host_resource(crate::value::HostResource::Unsupported)
            .unwrap();
        let err = vm
            .heap
            .alloc_host_resource(crate::value::HostResource::Unsupported)
            .unwrap_err();
        assert!(err.to_string().contains("4 resources (max 4)"), "{err}");
        drop(child);
        vm.heap
            .alloc_host_resource(crate::value::HostResource::Unsupported)
            .unwrap();
    }

    #[test]
    fn test_output_sink_streams_print_and_println() {
        let sink = Arc::new(CaptureOutputSink::default());
        let mut vm = compile_vm(
            "import __Builtin.Stdio
             val _ = BuiltinStdio.print \"a\" val _ = BuiltinStdio.println \"b\"",
        );
        vm.enable_output_capture();
        vm.set_output_sink(sink.clone());

        vm.run().unwrap();

        let streamed = sink.text.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(streamed, "ab\n");
        assert_eq!(vm.get_output().concat(), "ab\n");
    }

    #[test]
    fn test_io_limit_returns_runtime_error_on_stdout() {
        let mut vm = compile_vm("import __Builtin.Stdio\nval _ = BuiltinStdio.println \"abcd\"");
        vm.enable_output_capture();
        vm.set_max_io_bytes(4);

        let err = vm.run().unwrap_err();
        assert!(err.message.starts_with("stdout: io limit exceeded:"));
        assert!(vm.get_output().is_empty());
    }

    #[test]
    fn test_tracked_usage_reports_memory_and_io_bytes() {
        let mut vm = compile_vm(
            "import __Builtin.Stdio\nval pair = (1, 2)\nval _ = BuiltinStdio.println \"ok\"",
        );
        vm.enable_output_capture();

        vm.run().unwrap();

        assert!(vm.heap_live_bytes() > 0);
        assert!(vm.heap_peak_bytes() >= vm.heap_live_bytes());
        assert_eq!(vm.io_bytes_used(), 3);
    }

    #[test]
    fn test_read_stdin_uses_injected_buffer_once() {
        let mut vm = compile_vm(
            "import __Builtin.Stdio
             val first = BuiltinStdio.read_stdin () val second = BuiltinStdio.read_stdin ()",
        );
        vm.set_stdin_override("{\"path\":\"src/main.rs\"}".to_string());

        vm.run().unwrap();

        use crate::builtins::test_helpers::{heap_string, success};
        let read = |name| heap_string(success(*vm.get_global(name).unwrap(), &vm.heap), &vm.heap);
        assert_eq!(read("first"), r#"{"path":"src/main.rs"}"#);
        assert_eq!(read("second"), "");
    }

    // ── Capability / builder tests ───────────────────────────────────

    #[test]
    fn test_fuel_exhaustion() {
        let tokens = Lexer::new("fun loop n = loop (n + 1) val _ = loop 0", 0)
            .tokenize()
            .unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let (compiled, _) = Compiler::compile(program).unwrap();

        let mut vm = crate::builder::VMBuilder::new(compiled)
            .with_core()
            .max_fuel(1000)
            .build();

        let result = vm.run();
        assert!(result.is_err());
        assert!(result.unwrap_err().is_fuel_exhausted());
    }

    #[test]
    fn test_sandboxed_no_filesystem() {
        let tokens = Lexer::new("val x = 1 + 2", 0).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let (compiled, _) = Compiler::compile(program).unwrap();

        let mut vm = VMBuilder::new(compiled).with_core().build();
        vm.run().unwrap();
        match vm.get_global("x") {
            Some(Value::Int(3)) => {}
            other => panic!("expected Int(3), got {other:?}"),
        }
        assert!(vm.get_global("epoch_ms").is_some());
        #[cfg(feature = "builtin-date")]
        assert!(vm.get_global("date_utc_tz").is_some());
        // Filesystem and HTTP builtins should not exist
        assert!(vm.get_global("read_file").is_none());
        assert!(vm.get_global("write_file").is_none());
        assert!(vm.get_global("http_get").is_none());
    }

    #[cfg(feature = "builtin-exec")]
    #[cfg(unix)]
    #[test]
    fn test_exec_allows_resolved_absolute_path() {
        use crate::builder::ExecPolicy;
        use std::os::unix::fs::PermissionsExt;

        let root = temp_dir("exec-allowed");
        let script = root.join("allowed.sh");
        fs::write(&script, "#!/bin/sh\necho ok\n").unwrap();
        let mut perms = fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&script, perms).unwrap();

        let program = crate::test_support::compile_source_hermetic(&format!(
            "import Std.Exec\nimport Std.Result\nval (code, out, err) = case Exec.run {:?} [] of Result.Ok (Exec.Exited n, stdout, stderr) => (n, stdout, stderr) | _ => (~1, \"failed\", \"failed\")",
            script.to_string_lossy()
        ));
        let mut vm = VMBuilder::new(program)
            .with_core()
            .with_exec(ExecPolicy {
                allowed: vec![script.to_string_lossy().to_string()],
                rules: Vec::new(),
            })
            .build();

        vm.run().unwrap();
        assert_eq!(global_int(&vm, "code"), 0);
        assert_eq!(global_str(&vm, "out"), "ok\n");
        assert_eq!(global_str(&vm, "err"), "");

        let _ = fs::remove_dir_all(root);
    }

    #[cfg(feature = "builtin-exec")]
    #[cfg(unix)]
    #[test]
    fn test_exec_rejects_resolved_path_not_in_allowlist() {
        use crate::builder::ExecPolicy;
        use std::os::unix::fs::PermissionsExt;

        let root = temp_dir("exec-denied");
        let allowed = root.join("allowed.sh");
        let denied = root.join("denied.sh");
        fs::write(&allowed, "#!/bin/sh\necho allowed\n").unwrap();
        fs::write(&denied, "#!/bin/sh\necho denied\n").unwrap();
        for path in [&allowed, &denied] {
            let mut perms = fs::metadata(path).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(path, perms).unwrap();
        }

        let program = compile_program(&format!(
            "import __Builtin.Exec\nval _ = BuiltinExec.exec ({:?}, [])",
            denied.to_string_lossy()
        ));
        let mut vm = VMBuilder::new(program)
            .with_core()
            .with_exec(ExecPolicy {
                allowed: vec![allowed.to_string_lossy().to_string()],
                rules: Vec::new(),
            })
            .build();

        let err = vm.run().unwrap_err();
        assert!(err.message.contains("resolved to"));
        assert!(err.message.contains("matches no exec rule"));

        let _ = fs::remove_dir_all(root);
    }

    #[cfg(feature = "builtin-filesystem")]
    #[test]
    fn test_fs_root_rejects_list_dir_traversal() {
        let root = temp_dir("fs-root-list");
        let program = compile_program(
            "import __Builtin.Filesystem\nval _ = BuiltinFilesystem.list_entries \"../\"",
        );
        let mut vm = VMBuilder::new(program)
            .with_core()
            .with_filesystem(FilesystemPolicy {
                root: root.to_string_lossy().to_string(),
                // Importing __Builtin.Filesystem binds every member eagerly,
                // so the policy must enable them all; the root still scopes them.
                allow_read: true,
                allow_write: true,
                allow_delete: true,
            })
            .build();

        let err = vm.run().unwrap_err();
        assert!(err.message.contains("outside allowed root"));

        let _ = fs::remove_dir_all(root);
    }

    #[cfg(feature = "builtin-filesystem")]
    #[test]
    fn test_fs_root_allows_create_dir_for_missing_nested_child() {
        let root = temp_dir("fs-root-create");
        let program = compile_program(
            "import __Builtin.Filesystem\nval _ = BuiltinFilesystem.create_directory \"nested/a/b\"",
        );
        let mut vm = VMBuilder::new(program)
            .with_core()
            .with_filesystem(FilesystemPolicy {
                root: root.to_string_lossy().to_string(),
                // Importing __Builtin.Filesystem binds every member eagerly,
                // so the policy must enable them all; the root still scopes them.
                allow_read: true,
                allow_write: true,
                allow_delete: true,
            })
            .build();

        vm.run().unwrap();
        assert!(root.join("nested").join("a").join("b").is_dir());

        let _ = fs::remove_dir_all(root);
    }

    #[cfg(feature = "builtin-filesystem")]
    #[test]
    fn test_fs_root_rejects_glob_traversal() {
        let root = temp_dir("fs-root-glob");
        let program =
            compile_program("import __Builtin.Filesystem\nval _ = BuiltinFilesystem.glob \"../*\"");
        let mut vm = VMBuilder::new(program)
            .with_core()
            .with_filesystem(FilesystemPolicy {
                root: root.to_string_lossy().to_string(),
                // Importing __Builtin.Filesystem binds every member eagerly,
                // so the policy must enable them all; the root still scopes them.
                allow_read: true,
                allow_write: true,
                allow_delete: true,
            })
            .build();

        let err = vm.run().unwrap_err();
        assert!(err.message.contains("outside allowed root"));

        let _ = fs::remove_dir_all(root);
    }

    #[cfg(feature = "builtin-filesystem")]
    #[cfg(unix)]
    #[test]
    fn test_fs_root_rejects_walk_dir_symlink_escape() {
        use std::os::unix::fs::symlink;

        let base = temp_dir("fs-root-walk");
        let root = base.join("root");
        let outside = base.join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secret.txt"), "secret").unwrap();
        symlink(&outside, root.join("link")).unwrap();

        for missing in [false, true] {
            if missing {
                fs::remove_dir_all(&outside).unwrap();
            }
            for call in [r#"walk ".""#, r#"glob "*""#] {
                let program = compile_program(&format!(
                    "import __Builtin.Filesystem\nval _ = BuiltinFilesystem.{call}"
                ));
                let mut vm = VMBuilder::new(program)
                    .with_core()
                    .with_filesystem(FilesystemPolicy {
                        root: root.to_string_lossy().to_string(),
                        allow_read: true,
                        allow_write: true,
                        allow_delete: true,
                    })
                    .build();
                let err = vm.run().unwrap_err();
                if !missing {
                    assert!(err.message.contains("outside allowed root"));
                }
            }
        }

        let _ = fs::remove_dir_all(base);
    }

    #[cfg(feature = "builtin-filesystem")]
    #[test]
    fn test_fs_root_walk_dir_returns_deterministic_order() {
        let root = temp_dir("fs-root-walk-order");
        fs::create_dir_all(root.join("a")).unwrap();
        fs::write(root.join("c.txt"), "c").unwrap();
        fs::write(root.join("a").join("b.txt"), "b").unwrap();
        fs::write(root.join("b.txt"), "b").unwrap();

        let program = compile_program(
            "import __Builtin.Filesystem\nval files = BuiltinFilesystem.walk \".\"",
        );
        let mut vm = VMBuilder::new(program)
            .with_core()
            .with_filesystem(FilesystemPolicy {
                root: root.to_string_lossy().to_string(),
                // Importing __Builtin.Filesystem binds every member eagerly,
                // so the policy must enable them all; the root still scopes them.
                allow_read: true,
                allow_write: true,
                allow_delete: true,
            })
            .build();

        vm.run().unwrap();
        let files = global_string_list(&vm, "files");
        let canonical_root = fs::canonicalize(&root).unwrap();
        let expected = [
            canonical_root.join("a").join("b.txt"),
            canonical_root.join("b.txt"),
            canonical_root.join("c.txt"),
        ]
        .into_iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect::<Vec<_>>();
        assert_eq!(files, expected);

        let _ = fs::remove_dir_all(root);
    }

    #[cfg(feature = "builtin-filesystem")]
    #[cfg(unix)]
    #[test]
    fn test_fs_root_walk_dir_handles_symlink_cycle() {
        use std::os::unix::fs::symlink;

        let root = temp_dir("fs-root-walk-cycle");
        fs::write(root.join("file.txt"), "ok").unwrap();
        symlink(&root, root.join("loop")).unwrap();

        let program = compile_program(
            "import __Builtin.Filesystem\nval files = BuiltinFilesystem.walk \".\"",
        );
        let mut vm = VMBuilder::new(program)
            .with_core()
            .with_filesystem(FilesystemPolicy {
                root: root.to_string_lossy().to_string(),
                // Importing __Builtin.Filesystem binds every member eagerly,
                // so the policy must enable them all; the root still scopes them.
                allow_read: true,
                allow_write: true,
                allow_delete: true,
            })
            .build();

        vm.run().unwrap();
        let files = global_string_list(&vm, "files");
        assert_eq!(files.len(), 1);
        assert!(files[0].ends_with("file.txt"));

        let _ = fs::remove_dir_all(root);
    }
}
