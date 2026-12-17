use crate::builtins;
use crate::extension::{
    Extension, ExtensionFn, ExtensionState, NativeHost, check_builtin_capacity, check_table,
};
use crate::io_limits::IoLimits;
use crate::value::BuiltinFn;
use crate::vm::VM;
use hiko_builtin_meta::core_builtin_names;
use hiko_compile::chunk::CompiledProgram;
use std::collections::HashMap;
use std::time::Duration;

/// Policy for filesystem access.
#[cfg(feature = "builtin-filesystem")]
pub struct FilesystemPolicy {
    pub root: String,
    pub allow_read: bool,
    pub allow_write: bool,
    pub allow_delete: bool,
}

/// Policy for HTTP access.
#[cfg(feature = "builtin-http")]
pub struct HttpPolicy {
    pub allowed_hosts: Vec<String>,
}

/// Policy for direct command execution.
#[cfg(feature = "builtin-exec")]
pub struct ExecPolicy {
    /// Commands allowed with any arguments.
    pub allowed: Vec<String>,
    /// Commands allowed only with the arguments a rule gives.
    pub rules: Vec<ExecArgvRule>,
}

/// An `exec` rule that allows one argument vector, or a fixed prefix of
/// one. The command, `argv[0]`, is resolved like an `allowed` entry, and a
/// call matches by the resolved file, not by name. The arguments are
/// compared as strings, exactly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecArgvRule {
    pub argv: Vec<String>,
    /// Whether more arguments may follow `argv`.
    pub rest_any: bool,
}

impl ExecArgvRule {
    /// Whether `args`, the arguments after the command, satisfy this rule.
    pub fn args_match(&self, args: &[String]) -> bool {
        let fixed = self.argv.get(1..).unwrap_or(&[]);
        if self.rest_any {
            args.len() >= fixed.len() && args[..fixed.len()] == *fixed
        } else {
            args == fixed
        }
    }
}

/// Host-authorized state prepared once, before building the VM. Consumed
/// by the VM builder so installation cannot substitute a different host.
pub(crate) struct PreparedExtensions {
    native: NativeHost,
    states: Vec<(&'static Extension, ExtensionState)>,
}

impl PreparedExtensions {
    pub fn new(native: NativeHost) -> Self {
        Self {
            native,
            states: Vec::new(),
        }
    }

    pub fn extensions(&self) -> Vec<&'static Extension> {
        self.states.iter().map(|(ext, _)| *ext).collect()
    }

    pub(crate) fn with_extension(
        mut self,
        extension: &'static Extension,
        config: &toml::Value,
    ) -> Result<Self, String> {
        self.native.require_trusted()?;
        check_table(extension.name, config)?;
        let state = (extension.configure)(config)
            .map_err(|e| format!("extensions.{}: {e}", extension.name))?;
        self.states.push((extension, state));
        Ok(self)
    }
}

enum Registration {
    Core(BuiltinFn),
    Native(BuiltinFn),
}

/// Builder for creating VMs with specific capabilities.
pub struct VMBuilder {
    program: CompiledProgram,
    builtins: Vec<(&'static str, Registration)>,
    raw_count: usize,
    exec_allowed: Vec<String>,
    exec_rules: Vec<ExecArgvRule>,
    fs_root: String,
    fs_builtin_folders: HashMap<String, Vec<String>>,
    http_allowed_hosts: Vec<String>,
    http_allowed_hosts_by_builtin: HashMap<String, Vec<String>>,
    max_heap: Option<usize>,
    max_memory_bytes: Option<usize>,
    max_io_bytes: Option<u64>,
    io_limits: IoLimits,
    max_host_work: Option<u64>,
    max_host_resources: Option<usize>,
    host_resource_limits: HashMap<String, usize>,
    max_work: Option<u64>,
    max_live_processes: Option<u64>,
    max_spawns: Option<u64>,
    max_message_bytes: Option<u64>,
    max_join_group_bytes: Option<u64>,
    extensions: PreparedExtensions,
}

fn find_builtin(name: &str) -> Option<BuiltinFn> {
    builtins::builtin_entries()
        .into_iter()
        .find(|(n, _)| *n == name)
        .map(|(_, f)| f)
}

impl VMBuilder {
    pub fn new(program: CompiledProgram) -> Self {
        Self::new_with_host(program, NativeHost::default())
    }

    /// Choose native authority once, independently of any run configuration.
    pub fn new_with_host(program: CompiledProgram, native: NativeHost) -> Self {
        Self::from_prepared(program, PreparedExtensions::new(native))
    }

    pub(crate) fn from_prepared(program: CompiledProgram, extensions: PreparedExtensions) -> Self {
        Self {
            program,
            builtins: Vec::new(),
            raw_count: 0,
            exec_allowed: Vec::new(),
            exec_rules: Vec::new(),
            fs_root: String::new(),
            fs_builtin_folders: HashMap::new(),
            http_allowed_hosts: Vec::new(),
            http_allowed_hosts_by_builtin: HashMap::new(),
            max_heap: None,
            max_memory_bytes: None,
            max_io_bytes: None,
            io_limits: IoLimits::default(),
            max_host_work: None,
            max_host_resources: None,
            host_resource_limits: HashMap::new(),
            max_work: None,
            max_live_processes: None,
            max_spawns: None,
            max_message_bytes: None,
            max_join_group_bytes: None,
            extensions,
        }
    }

    /// Register a builtin by its public name.
    pub fn register_builtin_name(mut self, name: &'static str) -> Self {
        if !self.builtins.iter().any(|(existing, _)| *existing == name)
            && let Some(func) = find_builtin(name)
        {
            self.builtins.push((name, Registration::Core(func)));
        }
        self
    }

    /// Register a filesystem builtin with a per-builtin folder allowlist.
    #[cfg(feature = "builtin-filesystem")]
    pub fn allow_filesystem_builtin(mut self, name: &'static str, folders: Vec<String>) -> Self {
        self.fs_builtin_folders.insert(name.to_string(), folders);
        self.register_builtin_name(name)
    }

    /// Register an HTTP builtin with a per-builtin host allowlist.
    #[cfg(feature = "builtin-http")]
    pub fn allow_http_builtin(mut self, name: &'static str, allowed_hosts: Vec<String>) -> Self {
        self.http_allowed_hosts_by_builtin
            .insert(name.to_string(), allowed_hosts);
        self.register_builtin_name(name)
    }

    /// Include all builtins with no restrictions (current behavior).
    pub fn with_all(mut self) -> Self {
        self.raw_count = 0;
        self.builtins = builtins::builtin_entries()
            .into_iter()
            .map(|(name, f)| (name, Registration::Core(f)))
            .collect();
        self
    }

    /// Include core builtins (I/O, string ops, math, env, time).
    pub fn with_core(mut self) -> Self {
        for name in core_builtin_names() {
            self = self.register_builtin_name(name);
        }
        self
    }

    /// Include filesystem builtins filtered by policy.
    #[cfg(feature = "builtin-filesystem")]
    pub fn with_filesystem(mut self, policy: FilesystemPolicy) -> Self {
        self.fs_root = policy.root.clone();
        let fs_read = [
            "read_file",
            "read_file_bytes",
            "file_exists",
            "is_dir",
            "is_file",
            "list_dir",
            "path_join",
            "glob",
            "walk_dir",
        ];
        let fs_write = ["write_file", "create_dir"];
        let fs_delete = ["remove_file"];

        let folders = vec![policy.root.clone()];
        for name in fs_read {
            if policy.allow_read {
                self = self.allow_filesystem_builtin(name, folders.clone());
            }
        }
        for name in fs_write {
            if policy.allow_write {
                self = self.allow_filesystem_builtin(name, folders.clone());
            }
        }
        for name in fs_delete {
            if policy.allow_delete {
                self = self.allow_filesystem_builtin(name, folders.clone());
            }
        }
        self
    }

    /// Include HTTP builtins.
    #[cfg(feature = "builtin-http")]
    pub fn with_http(mut self, policy: HttpPolicy) -> Self {
        self.http_allowed_hosts = policy.allowed_hosts.clone();
        let http_names = [
            "http_get",
            "http",
            "http_json",
            "http_msgpack",
            "http_bytes",
        ];
        for name in http_names {
            self = self.allow_http_builtin(name, policy.allowed_hosts.clone());
        }
        self
    }

    /// Include the exit builtin.
    pub fn with_exit(self) -> Self {
        self.register_builtin_name("exit")
    }

    /// Include exec builtin with whitelisted commands. The timeout is
    /// [`VMBuilder::exec_timeout_ms`].
    #[cfg(feature = "builtin-exec")]
    pub fn with_exec(mut self, policy: ExecPolicy) -> Self {
        self.exec_allowed = policy.allowed;
        self.exec_rules = policy.rules;
        self.register_builtin_name("exec")
    }

    /// Register a custom host function.
    pub fn register(mut self, name: &'static str, func: BuiltinFn) -> Result<Self, String> {
        self.extensions.native.require_trusted()?;
        self.raw_count += 1;
        check_builtin_capacity(
            self.raw_count,
            self.extensions.states.iter().map(|(ext, _)| *ext),
        )?;
        self.builtins.push((name, Registration::Native(func)));
        Ok(self)
    }

    /// Turn on `extension` with its `[extensions.<name>]` run-config table:
    /// its builtins are registered and its state is set for every process.
    /// The program must have been compiled with the same extensions (see
    /// [`Extension::compile_surface`]).
    pub fn with_extension(
        mut self,
        extension: &'static Extension,
        config: &toml::Value,
    ) -> Result<Self, String> {
        self.extensions.native.require_trusted()?;
        let mut linked = self.extensions.extensions();
        linked.push(extension);
        Extension::validate_additions(&linked, self.extensions.states.len(), self.raw_count)?;
        self.extensions = self.extensions.with_extension(extension, config)?;
        Ok(self)
    }

    /// Set maximum heap size (in number of objects).
    ///
    /// Separate fixed runtime guards still apply to the VM value stack and
    /// call-frame stack; see `hiko_vm::DEFAULT_MAX_STACK_SLOTS` and
    /// `hiko_vm::DEFAULT_MAX_CALL_FRAMES`.
    pub fn max_heap(mut self, objects: usize) -> Self {
        self.max_heap = Some(objects);
        self
    }

    /// Set maximum work, currently measured in opcode executions.
    ///
    /// Separate fixed runtime guards still apply to the VM value stack and
    /// call-frame stack; see `hiko_vm::DEFAULT_MAX_STACK_SLOTS` and
    /// `hiko_vm::DEFAULT_MAX_CALL_FRAMES`.
    pub fn max_work(mut self, work: u64) -> Self {
        self.max_work = Some(work);
        self
    }

    /// Set maximum fuel, currently measured in opcode executions.
    ///
    /// This remains as a compatibility alias for `max_work`.
    pub fn max_fuel(self, fuel: u64) -> Self {
        self.max_work(fuel)
    }

    /// Set maximum tracked heap memory in bytes.
    pub fn max_memory_bytes(mut self, bytes: usize) -> Self {
        self.max_memory_bytes = Some(bytes);
        self
    }

    /// Set maximum cumulative I/O bytes charged to the VM.
    pub fn max_io_bytes(mut self, bytes: u64) -> Self {
        self.max_io_bytes = Some(bytes);
        self
    }

    /// Set the whole-request HTTP timeout in milliseconds.
    pub fn http_timeout_ms(mut self, ms: u64) -> Self {
        self.io_limits.http_timeout = Duration::from_millis(ms);
        self
    }

    /// Set the HTTP connect timeout in milliseconds.
    pub fn http_connect_timeout_ms(mut self, ms: u64) -> Self {
        self.io_limits.http_connect_timeout = Duration::from_millis(ms);
        self
    }

    /// Set the wall-clock timeout for one `exec` call in milliseconds.
    pub fn exec_timeout_ms(mut self, ms: u64) -> Self {
        self.io_limits.exec_timeout = Duration::from_millis(ms);
        self
    }

    /// Set the maximum bytes read from one HTTP response body.
    pub fn max_http_response_bytes(mut self, bytes: u64) -> Self {
        self.io_limits.max_http_response_bytes = bytes;
        self
    }

    /// Set the maximum bytes read from one file.
    pub fn max_file_read_bytes(mut self, bytes: u64) -> Self {
        self.io_limits.max_file_read_bytes = bytes;
        self
    }

    /// Set the maximum bytes read from each of `exec`'s stdout and stderr.
    pub fn max_exec_output_bytes(mut self, bytes: u64) -> Self {
        self.io_limits.max_exec_output_bytes = bytes;
        self
    }

    /// Set the maximum async I/O requests one process tree runs at once.
    pub fn max_concurrent_io(mut self, count: u64) -> Self {
        self.io_limits.max_concurrent_io = count;
        self
    }

    /// Set maximum host-work budget for CPU-bound builtin operations.
    pub fn max_host_work(mut self, work: u64) -> Self {
        self.max_host_work = Some(work);
        self
    }

    /// Set the maximum number of spawned processes alive at once in the
    /// process tree. The root is not counted. Defaults to
    /// [`crate::budget::DEFAULT_MAX_LIVE_PROCESSES`].
    pub fn max_live_processes(mut self, count: u64) -> Self {
        self.max_live_processes = Some(count);
        self
    }

    /// Set the maximum number of processes the process tree may spawn in
    /// total. Unlimited by default.
    pub fn max_spawns(mut self, count: u64) -> Self {
        self.max_spawns = Some(count);
        self
    }

    /// Set the largest value one spawn capture or child result may serialize
    /// to. Defaults to [`crate::sendable::DEFAULT_MAX_MESSAGE_BYTES`].
    pub fn max_message_bytes(mut self, bytes: u64) -> Self {
        self.max_message_bytes = Some(bytes);
        self
    }

    /// Set the finite logical storage budget shared by all bulk join groups
    /// in the process tree. Defaults to 64 MiB; independent of heap/messages.
    /// Construction-only: live usage is never reset by policy changes.
    pub fn max_join_group_bytes(mut self, bytes: u64) -> Self {
        self.max_join_group_bytes = Some(bytes);
        self
    }

    /// Set maximum total host resources.
    pub fn max_host_resources(mut self, count: usize) -> Self {
        self.max_host_resources = Some(count);
        self
    }

    /// Set per-kind host resource limits.
    pub fn host_resource_limits(mut self, limits: HashMap<String, usize>) -> Self {
        self.host_resource_limits = limits;
        self
    }

    /// Build the VM.
    pub fn build(self) -> VM {
        let mut vm = VM::from_program_with_host(self.program, self.extensions.native);
        for (name, registration) in self.builtins {
            match registration {
                Registration::Core(func) => vm.register_core_builtin(name, func),
                Registration::Native(func) => vm
                    .register_builtin(name, func)
                    .expect("host checked at registration"),
            }
        }
        for (extension, state) in self.extensions.states {
            for builtin in extension.builtins {
                match builtin.func {
                    ExtensionFn::Sync(func) => vm.register_builtin(builtin.name, func),
                    ExtensionFn::Async(prepare) => vm.register_async_builtin(builtin.name, prepare),
                }
                .expect("host checked before configure");
            }
            vm.heap.set_extension_state(extension.name, state);
        }

        vm.set_exec_policy(self.exec_allowed, self.exec_rules);
        vm.set_io_limits(self.io_limits);
        vm.set_fs_root(self.fs_root);
        vm.set_fs_builtin_folders(self.fs_builtin_folders);
        vm.set_http_allowed_hosts(self.http_allowed_hosts);
        vm.set_http_allowed_hosts_by_builtin(self.http_allowed_hosts_by_builtin);

        if let Some(max) = self.max_heap {
            vm.set_max_heap(max);
        }
        if let Some(max_memory_bytes) = self.max_memory_bytes {
            vm.set_max_memory_bytes(max_memory_bytes);
        }
        if let Some(max_io_bytes) = self.max_io_bytes {
            vm.set_max_io_bytes(max_io_bytes);
        }
        if let Some(max_host_work) = self.max_host_work {
            vm.set_max_host_work(max_host_work);
        }
        if let Some(max_host_resources) = self.max_host_resources {
            vm.set_max_host_resources(max_host_resources);
        }
        if !self.host_resource_limits.is_empty() {
            vm.set_host_resource_limits(self.host_resource_limits);
        }
        if let Some(work) = self.max_work {
            vm.set_max_work(work);
        }
        if let Some(count) = self.max_live_processes {
            vm.set_max_live_processes(count);
        }
        if let Some(count) = self.max_spawns {
            vm.set_max_spawns(count);
        }
        if let Some(bytes) = self.max_message_bytes {
            vm.set_max_message_bytes(bytes);
        }
        if let Some(bytes) = self.max_join_group_bytes {
            vm.configure_join_group_bytes(bytes);
        }

        vm
    }
}
