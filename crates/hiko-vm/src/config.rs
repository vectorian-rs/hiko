#[cfg(feature = "builtin-exec")]
use crate::builder::ExecPolicy as VmExecPolicy;
use crate::builder::{PreparedExtensions, VMBuilder};
use crate::extension::{Extension, NativeHost, ProviderExport};
use crate::vm::VM;
use hiko_builtin_meta::{
    capability_path_for_builtin as meta_capability_path_for_builtin,
    unrestricted_runtime_builtin_names,
};
use hiko_compile::chunk::CompiledProgram;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path};

/// Runtime/loadable run configuration.
/// This struct describes how a VM should be configured for a specific
/// invocation. It can also be embedded into generated artifacts by build tools.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunConfig {
    pub entry: Option<String>,
    #[serde(default)]
    pub limits: Limits,
    #[serde(default)]
    pub capabilities: Capabilities,
    /// `[extensions.<name>]` tables. Each turns on the extension of that
    /// name; the table is passed to its `configure`.
    #[serde(default)]
    pub extensions: BTreeMap<String, toml::Value>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub max_work: Option<u64>,
    pub max_fuel: Option<u64>,
    pub max_heap: Option<usize>,
    pub max_memory_bytes: Option<usize>,
    pub max_io_bytes: Option<u64>,
    pub max_host_work: Option<u64>,
    pub max_host_resources: Option<usize>,
    /// Spawned processes alive at once in the process tree (root not
    /// counted). Defaults to `crate::budget::DEFAULT_MAX_LIVE_PROCESSES`.
    pub max_live_processes: Option<u64>,
    /// Processes the process tree may spawn in total. Unlimited when unset.
    pub max_spawns: Option<u64>,
    /// Largest value one spawn capture or child result may serialize to.
    /// Defaults to `crate::sendable::DEFAULT_MAX_MESSAGE_BYTES`.
    pub max_message_bytes: Option<u64>,
    /// Independent tree-shared logical bulk-join storage. Defaults to 64 MiB.
    pub max_join_group_bytes: Option<u64>,
    #[serde(default)]
    pub host_resources: HashMap<String, usize>,
    /// Per-operation I/O limits. Unset keys use the defaults in
    /// `crate::io_limits`.
    pub http_timeout_ms: Option<u64>,
    pub http_connect_timeout_ms: Option<u64>,
    pub exec_timeout_ms: Option<u64>,
    pub max_http_response_bytes: Option<u64>,
    pub max_file_read_bytes: Option<u64>,
    pub max_exec_output_bytes: Option<u64>,
    pub max_concurrent_io: Option<u64>,
}

// The generated and in-process builders must apply exactly the same scalar
// limits. Keep the legacy max_fuel fallback here, not in two policy paths.
macro_rules! scalar_limits {
    ($($name:ident),+ $(,)?) => {
        impl Limits {
            fn apply(&self, mut builder: VMBuilder) -> VMBuilder {
                if let Some(work) = self.max_work.or(self.max_fuel) {
                    builder = builder.max_work(work);
                }
                $(if let Some(value) = self.$name {
                    builder = builder.$name(value);
                })+
                builder
            }

            fn emit(&self, out: &mut String) {
                if let Some(work) = self.max_work.or(self.max_fuel) {
                    out.push_str(&format!("            .max_work({work})\n"));
                }
                $(if let Some(value) = self.$name {
                    out.push_str(&format!("            .{}({value})\n", stringify!($name)));
                })+
            }
        }
    };
}

scalar_limits!(
    max_heap,
    max_memory_bytes,
    max_io_bytes,
    max_host_work,
    max_host_resources,
    max_live_processes,
    max_spawns,
    max_message_bytes,
    max_join_group_bytes,
    http_timeout_ms,
    http_connect_timeout_ms,
    exec_timeout_ms,
    max_http_response_bytes,
    max_file_read_bytes,
    max_exec_output_bytes,
    max_concurrent_io,
);

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct EnabledLeaf {
    #[serde(default)]
    enabled: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FolderLeaf {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    folders: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct HttpLeaf {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    allowed_hosts: Vec<String>,
}

/// The `exec` timeout is `[limits] exec_timeout_ms`.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ExecLeaf {
    #[serde(default)]
    enabled: bool,
    /// Commands allowed with any arguments.
    #[serde(default)]
    allowed_commands: Vec<String>,
    /// `[[capabilities.exec.run.allow]]`: commands allowed only with these
    /// arguments.
    #[serde(default)]
    allow: Vec<ExecAllowLeaf>,
}

/// One `allow` rule: the exact argv, or with `rest = "any"` a fixed prefix.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExecAllowLeaf {
    argv: Vec<String>,
    #[serde(default)]
    rest: ExecRest,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ExecRest {
    #[default]
    None,
    Any,
}

impl ExecAllowLeaf {
    #[cfg(feature = "builtin-exec")]
    fn rule(&self) -> crate::builder::ExecArgvRule {
        crate::builder::ExecArgvRule {
            argv: self.argv.clone(),
            rest_any: self.rest == ExecRest::Any,
        }
    }
}

macro_rules! enabled_family {
    ($name:ident { $($field:ident => $builtin:literal),* $(,)? }) => {
        #[derive(Debug, Clone, Deserialize, Default)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $($field: Option<EnabledLeaf>,)*
        }

        impl $name {
            fn apply(&self, mut builder: VMBuilder) -> VMBuilder {
                $(
                    if self.$field.as_ref().is_some_and(|leaf| leaf.enabled) {
                        builder = builder.register_builtin_name($builtin);
                    }
                )*
                builder
            }

            fn extend_enabled(&self, out: &mut BTreeSet<&'static str>) {
                $(
                    if self.$field.as_ref().is_some_and(|leaf| leaf.enabled) {
                        out.insert($builtin);
                    }
                )*
            }

            fn emit(&self, out: &mut String) {
                $(
                    if self.$field.as_ref().is_some_and(|leaf| leaf.enabled) {
                        out.push_str(&format!(
                            "            .register_builtin_name({:?})\n",
                            $builtin
                        ));
                    }
                )*
            }
        }
    };
}

macro_rules! folder_family {
    ($name:ident { $($field:ident => $builtin:literal),* $(,)? }) => {
        #[derive(Debug, Clone, Deserialize, Default)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $($field: Option<FolderLeaf>,)*
        }

        impl $name {
            fn apply(&self, builder: VMBuilder) -> VMBuilder {
                #[cfg(feature = "builtin-filesystem")]
                {
                    let mut builder = builder;
                    $(
                        if let Some(leaf) = &self.$field
                            && leaf.enabled
                        {
                            builder = builder.allow_filesystem_builtin($builtin, leaf.folders.clone());
                        }
                    )*
                    builder
                }
                #[cfg(not(feature = "builtin-filesystem"))]
                {
                    builder
                }
            }

            fn extend_enabled(&self, out: &mut BTreeSet<&'static str>) {
                $(
                    if let Some(leaf) = &self.$field
                        && leaf.enabled
                    {
                        out.insert($builtin);
                    }
                )*
            }

            fn emit(&self, out: &mut String) {
                $(
                    if let Some(leaf) = &self.$field
                        && leaf.enabled
                    {
                        out.push_str(&format!(
                            "            .allow_filesystem_builtin({:?}, vec![{}])\n",
                            $builtin,
                            rust_string_vec(&leaf.folders)
                        ));
                    }
                )*
            }
        }
    };
}

macro_rules! http_family {
    ($name:ident { $($field:ident => $builtin:literal),* $(,)? }) => {
        #[derive(Debug, Clone, Deserialize, Default)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $($field: Option<HttpLeaf>,)*
        }

        impl $name {
            fn apply(&self, builder: VMBuilder) -> VMBuilder {
                #[cfg(feature = "builtin-http")]
                {
                    let mut builder = builder;
                    $(
                        if let Some(leaf) = &self.$field
                            && leaf.enabled
                        {
                            builder = builder.allow_http_builtin($builtin, leaf.allowed_hosts.clone());
                        }
                    )*
                    builder
                }
                #[cfg(not(feature = "builtin-http"))]
                {
                    builder
                }
            }

            fn extend_enabled(&self, out: &mut BTreeSet<&'static str>) {
                $(
                    if let Some(leaf) = &self.$field
                        && leaf.enabled
                    {
                        out.insert($builtin);
                    }
                )*
            }

            fn emit(&self, out: &mut String) {
                $(
                    if let Some(leaf) = &self.$field
                        && leaf.enabled
                    {
                        out.push_str(&format!(
                            "            .allow_http_builtin({:?}, vec![{}])\n",
                            $builtin,
                            rust_string_vec(&leaf.allowed_hosts)
                        ));
                    }
                )*
            }
        }
    };
}

enabled_family!(FiberCapabilities {
    spawn => "spawn",
    join => "await_process_result",
    join_or_fail => "await_process",
    join_all => "fiber_await_all",
    cancel => "cancel",
    wait_any => "wait_any",
});

impl FiberCapabilities {
    fn requires_runtime(&self) -> bool {
        let mut enabled = BTreeSet::new();
        self.extend_enabled(&mut enabled);
        !enabled.is_empty()
    }
}

enabled_family!(StdioCapabilities {
    print => "print",
    println => "println",
    eprint => "eprint",
    eprintln => "eprintln",
    read_line => "read_line",
    read_stdin => "read_stdin",
});

enabled_family!(IntCapabilities {
    abs => "abs_int",
    of_string => "string_to_int",
    to_string => "int_to_string",
});

enabled_family!(FloatCapabilities {
    abs => "abs_float",
    ceil => "ceil",
    floor => "floor",
    of_int => "int_to_float",
    sqrt => "sqrt",
    to_string => "float_to_string",
});

enabled_family!(CharCapabilities {
    of_int => "int_to_char",
    to_int => "char_to_int",
});

enabled_family!(WordCapabilities {
    of_int => "int_to_word",
    of_string => "string_to_word",
    to_int => "word_to_int",
    to_string => "word_to_string",
});

enabled_family!(StringCapabilities {
    length => "string_length",
    byte_length => "string_byte_length",
    substring => "substring",
    contains => "string_contains",
    trim => "trim",
    split => "split",
    replace => "string_replace",
    starts_with => "starts_with",
    ends_with => "ends_with",
    upper => "to_upper",
    lower => "to_lower",
    join => "string_join",
});

enabled_family!(RegexCapabilities {
    matches => "regex_match",
    replace => "regex_replace",
});

enabled_family!(JsonCapabilities {
    parse => "json_parse",
    to_string => "json_to_string",
    get => "json_get",
    keys => "json_keys",
    length => "json_length",
});

enabled_family!(BytesCapabilities {
    length => "bytes_length",
    to_string => "bytes_to_string",
    of_string => "string_to_bytes",
    get => "bytes_get",
    slice => "bytes_slice",
});

enabled_family!(HashBlake3Capabilities {
    hash => "blake3",
});

/// Hash keys nest one level: `capabilities.hash.blake3.hash.<leaf>`.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct HashCapabilities {
    #[serde(default)]
    blake3: HashBlake3Capabilities,
}

impl HashCapabilities {
    fn apply(&self, builder: VMBuilder) -> VMBuilder {
        self.blake3.apply(builder)
    }

    fn extend_enabled(&self, out: &mut BTreeSet<&'static str>) {
        self.blake3.extend_enabled(out);
    }

    fn emit(&self, out: &mut String) {
        self.blake3.emit(out);
    }
}

enabled_family!(RandomCapabilities {
    entropy => "random_bytes",
    seed => "rng_seed",
    bytes => "rng_bytes",
    int_between => "rng_int",
});

enabled_family!(EnvCapabilities {
    get => "getenv",
});

enabled_family!(TimeCapabilities {
    epoch => "epoch",
    now => "epoch_ms",
    monotonic_now => "monotonic_ms",
    sleep => "sleep",
});

enabled_family!(PathCapabilities {
    join => "path_join",
});

folder_family!(FilesystemCapabilities {
    read_text => "read_file",
    read_bytes => "read_file_bytes",
    write_text => "write_file",
    exists => "file_exists",
    list_entries => "list_dir",
    remove => "remove_file",
    create_directory => "create_dir",
    is_directory => "is_dir",
    is_regular_file => "is_file",
    glob_matches => "glob",
    walk => "walk_dir",
});

http_family!(HttpClientCapabilities {
    get => "http_get",
    request => "http",
    request_json => "http_json",
    request_msgpack => "http_msgpack",
    request_bytes => "http_bytes",
});

/// HTTP keys nest one level: `capabilities.http.client.<leaf>`.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct HttpCapabilities {
    #[serde(default)]
    client: HttpClientCapabilities,
}

impl HttpCapabilities {
    fn apply(&self, builder: VMBuilder) -> VMBuilder {
        self.client.apply(builder)
    }

    fn extend_enabled(&self, out: &mut BTreeSet<&'static str>) {
        self.client.extend_enabled(out);
    }

    fn emit(&self, out: &mut String) {
        self.client.emit(out);
    }
}

enabled_family!(SystemCapabilities {
    exit => "exit",
    panic => "panic",
});

enabled_family!(TestingCapabilities {
    check => "assert",
    equal => "assert_eq",
});

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ExecCapabilities {
    run: Option<ExecLeaf>,
}

impl ExecCapabilities {
    fn apply(&self, builder: VMBuilder) -> VMBuilder {
        if let Some(leaf) = &self.run
            && leaf.enabled
        {
            #[cfg(feature = "builtin-exec")]
            {
                return builder.with_exec(VmExecPolicy {
                    allowed: leaf.allowed_commands.clone(),
                    rules: leaf.allow.iter().map(ExecAllowLeaf::rule).collect(),
                });
            }
        }
        builder
    }

    fn emit(&self, out: &mut String) {
        if let Some(leaf) = &self.run
            && leaf.enabled
        {
            let rules: Vec<String> = leaf
                .allow
                .iter()
                .map(|rule| {
                    format!(
                        "hiko_vm::builder::ExecArgvRule {{ argv: vec![{}], rest_any: {} }}",
                        rust_string_vec(&rule.argv),
                        rule.rest == ExecRest::Any
                    )
                })
                .collect();
            out.push_str(&format!(
                "            .with_exec(hiko_vm::builder::ExecPolicy {{\n\
                 \x20               allowed: vec![{}],\n\
                 \x20               rules: vec![{}],\n\
                 \x20           }})\n",
                rust_string_vec(&leaf.allowed_commands),
                rules.join(", "),
            ));
        }
    }

    fn extend_enabled(&self, out: &mut BTreeSet<&'static str>) {
        if let Some(leaf) = &self.run
            && leaf.enabled
        {
            out.insert("exec");
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Capabilities {
    #[serde(default)]
    pub stdio: StdioCapabilities,
    #[serde(default)]
    pub int: IntCapabilities,
    #[serde(default)]
    pub float: FloatCapabilities,
    #[serde(default)]
    pub char: CharCapabilities,
    #[serde(default)]
    pub word: WordCapabilities,
    #[serde(default)]
    pub string: StringCapabilities,
    #[serde(default)]
    pub regex: RegexCapabilities,
    #[serde(default)]
    pub json: JsonCapabilities,
    /// Authority for the independent forward-only reader family; default false.
    #[serde(default)]
    pub json_reader: bool,
    #[serde(default)]
    pub bytes: BytesCapabilities,
    #[serde(default)]
    pub hash: HashCapabilities,
    #[serde(default)]
    pub random: RandomCapabilities,
    #[serde(default)]
    pub env: EnvCapabilities,
    #[serde(default)]
    pub time: TimeCapabilities,
    #[serde(default)]
    pub fiber: FiberCapabilities,
    #[serde(default)]
    pub path: PathCapabilities,
    #[serde(default)]
    pub filesystem: FilesystemCapabilities,
    #[serde(default)]
    pub http: HttpCapabilities,
    #[serde(default)]
    pub exec: ExecCapabilities,
    #[serde(default)]
    pub system: SystemCapabilities,
    #[serde(default)]
    pub testing: TestingCapabilities,
}

impl Capabilities {
    fn json_reader_names(&self) -> impl Iterator<Item = &'static str> + '_ {
        hiko_builtin_meta::JSON_READER_BUILTINS
            .iter()
            .filter(|_| self.json_reader)
            .map(|meta| meta.name)
    }
    fn apply(&self, builder: VMBuilder) -> VMBuilder {
        let builder = self.stdio.apply(builder);
        let builder = self.int.apply(builder);
        let builder = self.float.apply(builder);
        let builder = self.char.apply(builder);
        let builder = self.word.apply(builder);
        let builder = self.string.apply(builder);
        let builder = self.regex.apply(builder);
        let mut builder = self.json.apply(builder);
        for name in self.json_reader_names() {
            builder = builder.register_builtin_name(name);
        }
        let builder = self.bytes.apply(builder);
        let builder = self.hash.apply(builder);
        let builder = self.random.apply(builder);
        let builder = self.env.apply(builder);
        let builder = self.time.apply(builder);
        let builder = self.fiber.apply(builder);
        let builder = self.path.apply(builder);
        let builder = self.filesystem.apply(builder);
        let builder = self.http.apply(builder);
        let builder = self.exec.apply(builder);
        let builder = self.system.apply(builder);
        self.testing.apply(builder)
    }

    fn emit(&self, out: &mut String) {
        self.stdio.emit(out);
        self.int.emit(out);
        self.float.emit(out);
        self.char.emit(out);
        self.word.emit(out);
        self.string.emit(out);
        self.regex.emit(out);
        self.json.emit(out);
        for name in self.json_reader_names() {
            out.push_str(&format!("            .register_builtin_name({name:?})\n"));
        }
        self.bytes.emit(out);
        self.hash.emit(out);
        self.random.emit(out);
        self.env.emit(out);
        self.time.emit(out);
        self.fiber.emit(out);
        self.path.emit(out);
        self.filesystem.emit(out);
        self.http.emit(out);
        self.exec.emit(out);
        self.system.emit(out);
        self.testing.emit(out);
    }

    fn enabled_builtin_names(&self) -> BTreeSet<&'static str> {
        let mut out: BTreeSet<_> = unrestricted_runtime_builtin_names().collect();
        self.stdio.extend_enabled(&mut out);
        self.int.extend_enabled(&mut out);
        self.float.extend_enabled(&mut out);
        self.char.extend_enabled(&mut out);
        self.word.extend_enabled(&mut out);
        self.string.extend_enabled(&mut out);
        self.regex.extend_enabled(&mut out);
        self.json.extend_enabled(&mut out);
        out.extend(self.json_reader_names());
        self.bytes.extend_enabled(&mut out);
        self.hash.extend_enabled(&mut out);
        self.random.extend_enabled(&mut out);
        self.env.extend_enabled(&mut out);
        self.time.extend_enabled(&mut out);
        self.fiber.extend_enabled(&mut out);
        self.path.extend_enabled(&mut out);
        self.filesystem.extend_enabled(&mut out);
        self.http.extend_enabled(&mut out);
        self.exec.extend_enabled(&mut out);
        self.system.extend_enabled(&mut out);
        self.testing.extend_enabled(&mut out);
        out
    }

    fn requires_runtime(&self) -> bool {
        self.fiber.requires_runtime()
    }
}

fn rust_string_vec(values: &[String]) -> String {
    values
        .iter()
        .map(|value| format!("{value:?}.into()"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn path_uses_parent_dir(path: &str) -> bool {
    Path::new(path)
        .components()
        .any(|component| matches!(component, Component::ParentDir))
}

fn validate_config_paths(config: &RunConfig) -> Result<(), String> {
    if let Some(entry) = &config.entry
        && path_uses_parent_dir(entry)
    {
        return Err(format!(
            "entry path must not contain '..': {entry:?} (use a cwd-relative './...' path or an absolute path)"
        ));
    }

    let filesystem_families = [
        config.capabilities.filesystem.read_text.as_ref(),
        config.capabilities.filesystem.read_bytes.as_ref(),
        config.capabilities.filesystem.write_text.as_ref(),
        config.capabilities.filesystem.exists.as_ref(),
        config.capabilities.filesystem.list_entries.as_ref(),
        config.capabilities.filesystem.remove.as_ref(),
        config.capabilities.filesystem.create_directory.as_ref(),
        config.capabilities.filesystem.is_directory.as_ref(),
        config.capabilities.filesystem.is_regular_file.as_ref(),
        config.capabilities.filesystem.glob_matches.as_ref(),
        config.capabilities.filesystem.walk.as_ref(),
    ];

    if let Some(exec) = &config.capabilities.exec.run {
        for rule in &exec.allow {
            if rule.argv.is_empty() || rule.argv[0].is_empty() {
                return Err("exec allow rules need a command: argv must not be empty".into());
            }
            if rule.argv.iter().any(|arg| arg.contains('\0')) {
                return Err(format!("exec allow rule {:?} contains NUL", rule.argv));
            }
        }
    }

    for leaf in filesystem_families.into_iter().flatten() {
        for folder in &leaf.folders {
            if path_uses_parent_dir(folder) {
                return Err(format!(
                    "filesystem folder paths must not contain '..': {folder:?} (use a cwd-relative './...' path or an absolute path)"
                ));
            }
        }
    }

    Ok(())
}

/// Where a binary generated by `build-vm` gets its program and modules
/// ([`RunConfig::to_rust_source_for`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratedProgram {
    /// The script named on the command line (or the config's `entry`), with
    /// locked library imports from the verified cache at run time.
    ScriptArgument,
    /// Library imports resolve only from `embedded::SOURCES`, a module that
    /// `build-vm` writes next to `main.rs`. With `script`, the program is
    /// `embedded::SCRIPT` and the binary refuses any argument.
    Sealed { script: bool },
}

/// A validated, immutable set of library exports owned by a Rust host.
#[derive(Default)]
pub struct ProviderRegistry {
    exports: BTreeMap<&'static str, &'static ProviderExport>,
    host: NativeHost,
}

impl ProviderRegistry {
    pub fn new(exports: &[&ProviderExport], host: NativeHost) -> Result<Self, String> {
        let linked: Vec<_> = exports.iter().map(|p| p.extension).collect();
        Extension::validate_linked(&linked)?;
        let mut crates = BTreeSet::new();
        let mut by_name = BTreeMap::new();
        for &export in exports {
            if !crates.insert(export.export_crate()?) {
                return Err(format!(
                    "duplicate provider crate for '{}'",
                    export.extension.name
                ));
            }
            let mut features = BTreeSet::new();
            for &(name, _) in export.features {
                if !features.insert(name) {
                    return Err(format!(
                        "duplicate provider feature '{name}' for '{}'",
                        export.extension.name
                    ));
                }
            }
            // validate_linked already rejected duplicate extension names.
            by_name.insert(export.extension.name, export.declaration);
        }
        Ok(Self {
            exports: by_name,
            host,
        })
    }

    /// Check every selected table before creating any provider state.
    pub fn select<'a>(&self, config: &'a RunConfig) -> Result<ProviderSelection<'a>, String> {
        self.select_with_error(config, "is not in this build of hiko")
    }

    fn select_with_error<'a>(
        &self,
        config: &'a RunConfig,
        missing: &str,
    ) -> Result<ProviderSelection<'a>, String> {
        let exports = config.select_extensions(|name| self.exports.get(name).copied(), missing)?;
        for export in &exports {
            export.validate_table(self.host, &config.extensions[export.extension.name])?;
        }
        Ok(ProviderSelection {
            config,
            exports,
            host: self.host,
        })
    }
}

/// The same checked policy and exports supply compilation, generation and startup.
pub struct ProviderSelection<'a> {
    config: &'a RunConfig,
    exports: Vec<&'static ProviderExport>,
    host: NativeHost,
}

impl<'a> ProviderSelection<'a> {
    pub fn extensions(&self) -> Vec<&'static Extension> {
        self.exports.iter().map(|p| p.extension).collect()
    }

    pub fn prepare(self) -> Result<PreparedRun<'a>, String> {
        self.config
            .configure_selected(self.exports.iter().map(|p| p.extension), self.host)
    }

    pub fn to_rust_source(&self, program: GeneratedProgram) -> Result<String, String> {
        self.config.emit_source(program, &self.exports, self.host)
    }
}

/// Prepared provider state cannot be applied to another policy or survive
/// mutation of this one.
///
/// ```compile_fail,E0502
/// use hiko_vm::{config::RunConfig, extension::NativeHost};
/// let mut config = RunConfig::default();
/// let prepared = config.prepare_extensions(&[], NativeHost::Deny).unwrap();
/// config.extensions.clear();
/// let _ = prepared.extensions();
/// ```
pub struct PreparedRun<'a> {
    config: &'a RunConfig,
    extensions: PreparedExtensions,
}

impl PreparedRun<'_> {
    pub fn extensions(&self) -> Vec<&'static Extension> {
        self.extensions.extensions()
    }

    pub fn into_builder(self, program: CompiledProgram) -> VMBuilder {
        self.config
            .apply_to_builder(VMBuilder::from_prepared(program, self.extensions))
    }

    /// Generated hosts prepare only the extension tables. Their emitted builder
    /// chain supplies all core policy, including the generator's runtime aliases.
    #[doc(hidden)]
    pub fn into_builder_for_generated(self, program: CompiledProgram) -> VMBuilder {
        VMBuilder::from_prepared(program, self.extensions)
    }
}

impl Default for RunConfig {
    #[allow(clippy::derivable_impls)]
    fn default() -> Self {
        Self {
            entry: None,
            limits: Limits::default(),
            capabilities: Capabilities::default(),
            extensions: BTreeMap::new(),
        }
    }
}

/// Former capability keys and the builtin each one gated, used only to
/// explain a failed policy parse; the replacement key is read from the
/// builtin metadata, so this table cannot drift from the live keys.
/// There are no compatibility aliases: old keys fail.
const RENAMED_CAPABILITY_KEYS: &[(&str, &str)] = &[
    ("capabilities.bytes.bytes_get", "bytes_get"),
    ("capabilities.bytes.bytes_length", "bytes_length"),
    ("capabilities.bytes.bytes_slice", "bytes_slice"),
    ("capabilities.bytes.bytes_to_string", "bytes_to_string"),
    ("capabilities.bytes.string_to_bytes", "string_to_bytes"),
    ("capabilities.convert.char_to_int", "char_to_int"),
    ("capabilities.convert.float_to_string", "float_to_string"),
    ("capabilities.convert.int_to_char", "int_to_char"),
    ("capabilities.convert.int_to_float", "int_to_float"),
    ("capabilities.convert.int_to_string", "int_to_string"),
    ("capabilities.convert.int_to_word", "int_to_word"),
    ("capabilities.convert.string_to_int", "string_to_int"),
    ("capabilities.convert.string_to_word", "string_to_word"),
    ("capabilities.convert.word_to_int", "word_to_int"),
    ("capabilities.convert.word_to_string", "word_to_string"),
    ("capabilities.env.getenv", "getenv"),
    ("capabilities.exec.exec", "exec"),
    ("capabilities.fiber.fiber_await_all", "fiber_await_all"),
    ("capabilities.filesystem.create_dir", "create_dir"),
    ("capabilities.filesystem.file_exists", "file_exists"),
    ("capabilities.filesystem.glob", "glob"),
    ("capabilities.filesystem.is_dir", "is_dir"),
    ("capabilities.filesystem.is_file", "is_file"),
    ("capabilities.filesystem.list_dir", "list_dir"),
    ("capabilities.filesystem.read_file", "read_file"),
    ("capabilities.filesystem.read_file_bytes", "read_file_bytes"),
    ("capabilities.filesystem.remove_file", "remove_file"),
    ("capabilities.filesystem.walk_dir", "walk_dir"),
    ("capabilities.filesystem.write_file", "write_file"),
    ("capabilities.hash.blake3", "blake3"),
    ("capabilities.http.http", "http"),
    ("capabilities.http.http_bytes", "http_bytes"),
    ("capabilities.http.http_get", "http_get"),
    ("capabilities.http.http_json", "http_json"),
    ("capabilities.http.http_msgpack", "http_msgpack"),
    ("capabilities.json.json_get", "json_get"),
    ("capabilities.json.json_keys", "json_keys"),
    ("capabilities.json.json_length", "json_length"),
    ("capabilities.json.json_parse", "json_parse"),
    ("capabilities.json.json_to_string", "json_to_string"),
    ("capabilities.math.abs_float", "abs_float"),
    ("capabilities.math.abs_int", "abs_int"),
    ("capabilities.math.ceil", "ceil"),
    ("capabilities.math.floor", "floor"),
    ("capabilities.math.sqrt", "sqrt"),
    ("capabilities.path.path_join", "path_join"),
    ("capabilities.process.await_process", "await_process"),
    ("capabilities.process.await_process", "await_process_result"),
    ("capabilities.process.cancel", "cancel"),
    ("capabilities.process.spawn", "spawn"),
    ("capabilities.process.wait_any", "wait_any"),
    ("capabilities.random.random_bytes", "random_bytes"),
    ("capabilities.random.rng_bytes", "rng_bytes"),
    ("capabilities.random.rng_int", "rng_int"),
    ("capabilities.random.rng_seed", "rng_seed"),
    ("capabilities.regex.regex_match", "regex_match"),
    ("capabilities.regex.regex_replace", "regex_replace"),
    ("capabilities.string.string_contains", "string_contains"),
    ("capabilities.string.string_join", "string_join"),
    ("capabilities.string.string_length", "string_length"),
    ("capabilities.string.string_replace", "string_replace"),
    ("capabilities.string.to_lower", "to_lower"),
    ("capabilities.string.to_upper", "to_upper"),
    ("capabilities.testing.assert", "assert"),
    ("capabilities.testing.assert_eq", "assert_eq"),
    ("capabilities.testing.panic", "panic"),
    ("capabilities.time.epoch_ms", "epoch_ms"),
    ("capabilities.time.monotonic_ms", "monotonic_ms"),
];

/// Guidance when a policy parse failed on a pre-#186 capability key. The
/// serde error names the unknown field; only old keys containing that exact
/// segment are suggested, so unrelated parse errors stay unchanged.
fn old_capability_key_guidance(message: &str) -> Option<String> {
    let field = message.split("unknown field `").nth(1)?.split('`').next()?;
    if field == "date" {
        return Some(
            "the capabilities.date family was removed; date operations need no capability".into(),
        );
    }
    let renames: Vec<String> = RENAMED_CAPABILITY_KEYS
        .iter()
        .filter(|(old, _)| old.split('.').any(|segment| segment == field))
        .filter_map(|(old, builtin)| {
            let new = meta_capability_path_for_builtin(builtin)?;
            Some(format!("{old} is now {new}"))
        })
        .take(3)
        .collect();
    if renames.is_empty() {
        None
    } else {
        Some(renames.join("; "))
    }
}

impl RunConfig {
    /// Parse a run config from TOML text.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        let config: Self = toml::from_str(text).map_err(|e| {
            let mut message = hiko_compile::compiler::toml_error_text(&e, text);
            if let Some(guidance) = old_capability_key_guidance(&message) {
                message.push_str("; ");
                message.push_str(&guidance);
            }
            message
        })?;
        validate_config_paths(&config)?;
        Ok(config)
    }

    /// Add core grants and limits to a builder. This does not revoke prior
    /// registrations or select extensions. Start fresh for a different policy.
    pub fn apply_to_builder(&self, mut builder: VMBuilder) -> VMBuilder {
        for name in unrestricted_runtime_builtin_names() {
            builder = builder.register_builtin_name(name);
        }
        builder = self.capabilities.apply(builder);

        builder = self.limits.apply(builder);
        if !self.limits.host_resources.is_empty() {
            builder = builder.host_resource_limits(self.limits.host_resources.clone());
        }
        builder
    }

    /// Build under default host authority. Any requested extension is unavailable.
    pub fn build_vm(&self, program: CompiledProgram) -> Result<VM, String> {
        self.build_vm_with_extensions(program, &[], NativeHost::Deny)
    }

    /// The extensions this config turns on, from the ones linked into the
    /// host. A table for an extension that is not linked is an error.
    pub fn configured_extensions(
        &self,
        linked: &[&'static Extension],
    ) -> Result<Vec<&'static Extension>, String> {
        Extension::validate_linked(linked)?;
        self.select_extensions(
            |name| linked.iter().copied().find(|ext| ext.name == name),
            "is not in this build of hiko",
        )
    }

    fn select_extensions<T>(
        &self,
        lookup: impl Fn(&str) -> Option<T>,
        missing: &str,
    ) -> Result<Vec<T>, String> {
        self.extensions
            .iter()
            .map(|(name, table)| {
                let item = lookup(name).ok_or_else(|| format!("extension '{name}' {missing}"))?;
                crate::extension::check_table(name, table)?;
                Ok(item)
            })
            .collect()
    }

    /// Like [`RunConfig::build_vm`], with the extensions this config turns
    /// on. Compile the program with
    /// `Extension::compile_surface(&config.configured_extensions(linked)?)`.
    pub fn build_vm_with_extensions(
        &self,
        program: CompiledProgram,
        linked: &[&'static Extension],
        host: NativeHost,
    ) -> Result<VM, String> {
        let prepared = self.prepare_extensions(linked, host)?;
        Ok(prepared.into_builder(program).build())
    }

    /// Validate the registry and configure selected providers once, before
    /// compilation. Install this same state with [`PreparedRun::into_builder`].
    pub fn prepare_extensions(
        &self,
        linked: &[&'static Extension],
        host: NativeHost,
    ) -> Result<PreparedRun<'_>, String> {
        self.configure_selected(self.configured_extensions(linked)?, host)
    }

    fn configure_selected(
        &self,
        selected: impl IntoIterator<Item = &'static Extension>,
        host: NativeHost,
    ) -> Result<PreparedRun<'_>, String> {
        let mut prepared = PreparedExtensions::new(host);
        for extension in selected {
            prepared = prepared.with_extension(extension, &self.extensions[extension.name])?;
        }
        Ok(PreparedRun {
            config: self,
            extensions: prepared,
        })
    }

    /// Return builtin names enabled by this run config, including internal
    /// runtime-support builtins that do not have a policy capability leaf.
    pub fn enabled_builtin_names(&self) -> BTreeSet<&'static str> {
        self.capabilities.enabled_builtin_names()
    }

    /// Builtin names this config enables, including those of the
    /// extensions it turns on from `linked`.
    pub fn enabled_builtin_names_with_extensions(
        &self,
        linked: &[&'static Extension],
    ) -> BTreeSet<&'static str> {
        let mut names = self.enabled_builtin_names();
        for extension in linked {
            if self.extensions.contains_key(extension.name) {
                names.extend(extension.builtins.iter().map(|builtin| builtin.name));
            }
        }
        names
    }

    /// Return whether this config enables process builtins that need the
    /// runtime scheduler instead of direct `VM::run()`.
    pub fn requires_runtime(&self) -> bool {
        self.capabilities.requires_runtime()
    }

    /// Return the config leaf path that enables a builtin, if it is modeled
    /// as a capability leaf in the run config surface.
    pub fn capability_path_for_builtin(name: &str) -> Option<&'static str> {
        meta_capability_path_for_builtin(name)
    }

    /// Generate Rust source code for a main.rs that bakes this config in.
    ///
    /// A config that turns on extensions is an error here: the generated
    /// crate must link them ([`RunConfig::to_rust_source_for`]).
    pub fn to_rust_source(&self) -> Result<String, String> {
        self.to_rust_source_for(GeneratedProgram::ScriptArgument, &[], NativeHost::default())
    }

    /// Like [`RunConfig::to_rust_source`], choosing where the generated
    /// binary gets its program and modules.
    ///
    /// Pass the trusted library exports declared with [`export_provider!`](crate::export_provider).
    /// The generated crate must link the same provider crates and features.
    pub fn to_rust_source_for(
        &self,
        program: GeneratedProgram,
        extensions: &[&ProviderExport],
        host: NativeHost,
    ) -> Result<String, String> {
        ProviderRegistry::new(extensions, host)?
            .select_with_error(self, "has no crate to link")?
            .to_rust_source(program)
    }

    fn emit_source(
        &self,
        program: GeneratedProgram,
        selected: &[&ProviderExport],
        host: NativeHost,
    ) -> Result<String, String> {
        let mut s = String::new();
        if selected.is_empty() {
            s.push_str("use hiko_vm::builder::VMBuilder;\n");
        }
        s.push_str("use hiko_compile::compiler::{Compiler, ModuleLoaderOptions};\n");
        s.push_str("use hiko_syntax::lexer::Lexer;\n");
        s.push_str("use hiko_syntax::parser::Parser;\n\n");
        if program != GeneratedProgram::ScriptArgument {
            s.push_str("mod embedded;\n\n");
        }
        if !selected.is_empty() {
            let tables = toml::to_string(&BTreeMap::from([("extensions", &self.extensions)]))
                .map_err(|e| format!("cannot write the [extensions] tables: {e}"))?;
            s.push_str("/// The run config's `[extensions]` tables.\n");
            s.push_str(&format!("static EXTENSIONS: &str = {tables:?};\n\n"));
        }
        s.push_str("fn main() {\n");
        let embedded_script = program == (GeneratedProgram::Sealed { script: true });
        if embedded_script {
            s.push_str(
                r#"    if std::env::args().len() > 1 {
        eprintln!("error: this artifact runs only its embedded script and takes no arguments");
        std::process::exit(2);
    }
    let source = embedded::SCRIPT;
"#,
            );
        } else {
            let fallback = match &self.entry {
                Some(entry) => format!("unwrap_or_else(|| {entry:?}.to_string())"),
                None => "expect(\"usage: <script.hml>\")".into(),
            };
            s.push_str(&format!(
                r#"    let path = std::env::args().nth(1).{fallback};
    let source = std::fs::read_to_string(&path).expect("cannot read file");
"#
            ));
        }
        s.push_str(
            r#"    let tokens = Lexer::new(&source, 0).tokenize().expect("lex error");
    let program = Parser::new(tokens).parse_program().expect("parse error");
"#,
        );
        s.push_str(match program {
            GeneratedProgram::ScriptArgument => "    let options = ModuleLoaderOptions::default();\n",
            GeneratedProgram::Sealed { .. } => "    let options = ModuleLoaderOptions { embedded: Some(&embedded::SOURCES), ..ModuleLoaderOptions::default() };\n",
        });
        if !selected.is_empty() {
            let list = selected
                .iter()
                .map(|p| format!("&{}", p.path))
                .collect::<Vec<_>>()
                .join(", ");
            s.push_str(&format!(
                "    let exports: [&'static hiko_vm::extension::ProviderExport; {}] = [{list}];\n",
                selected.len()
            ));
            for (i, export) in selected.iter().enumerate() {
                // The same pinned Rust source can expose different Hiko code under
                // another profile, target or unified Cargo feature set.
                let ext = export.extension;
                let builtins = export
                    .builtin_registrations()
                    .map(|(name, vars, ty, asynchronous)| {
                        format!("({name:?}, &{vars:?}, {ty:?}, {asynchronous})")
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                s.push_str(&format!(
                    r#"    let export = exports[{i}];
    let ext = export.extension;
    let features: &[(&str, bool)] = &{:?};
    let types: &[&str] = &{:?};
    let modules: &[(&str, &str)] = &{:?};
    let requires: &[&str] = &{:?};
    let builtins: &[hiko_vm::extension::BuiltinRegistration] = &[{builtins}];
    if ext.name != {:?} || export.features != features || ext.types != types
        || ext.modules != modules || ext.requires != requires
        || !export.builtin_registrations().eq(builtins.iter().copied()) {{
        eprintln!("error: linked provider differs from generated registration");
        std::process::exit(1);
    }}
"#,
                    export.features, ext.types, ext.modules, ext.requires, ext.name
                ));
            }
            let NativeHost::Trusted {
                max_live_calls,
                max_calls,
            } = host
            else {
                unreachable!("checked before generation")
            };
            s.push_str(&format!("    let native: hiko_vm::extension::NativeHost = hiko_vm::extension::NativeHost::Trusted {{ max_live_calls: {max_live_calls}, max_calls: {max_calls} }};\n"));
            s.push_str(
                r#"    fn fail<T>(e: String) -> T {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
    let config = hiko_vm::config::RunConfig::from_toml(EXTENSIONS).unwrap_or_else(fail);
    let selection = hiko_vm::config::ProviderRegistry::new(&exports, native)
        .and_then(|registry| registry.select(&config)).unwrap_or_else(fail);
    let surface = hiko_vm::extension::Extension::compile_surface(&selection.extensions());
    let options = ModuleLoaderOptions { extensions: surface, ..options };
"#,
            );
        }
        let compile = if embedded_script {
            "compile_embedded_script(program, options, &embedded::PROJECT)"
        } else {
            "compile_file_with_options(program, std::path::Path::new(&path), options)"
        };
        s.push_str(&format!(
            "    let (compiled, _) = Compiler::{compile}.expect(\"compile error\");\n"
        ));
        s.push_str("    let mut vm = {\n");
        if selected.is_empty() {
            s.push_str("        let builder = VMBuilder::new(compiled)\n");
        } else {
            s.push_str("        let prepared = selection.prepare().unwrap_or_else(fail);\n");
            s.push_str("        let builder = prepared.into_builder_for_generated(compiled)\n");
        }
        for name in unrestricted_runtime_builtin_names() {
            s.push_str(&format!("            .register_builtin_name({name:?})\n"));
        }
        self.capabilities.emit(&mut s);
        self.limits.emit(&mut s);
        if !self.limits.host_resources.is_empty() {
            let mut limits: Vec<_> = self.limits.host_resources.iter().collect();
            limits.sort_by_key(|(left, _)| *left);
            s.push_str("            .host_resource_limits(std::collections::HashMap::from([\n");
            for (kind, limit) in limits {
                let kind = kind.replace('\\', "\\\\").replace('"', "\\\"");
                s.push_str(&format!(
                    "                (\"{kind}\".to_string(), {limit}usize),\n"
                ));
            }
            s.push_str("            ]))\n");
        }
        s.push_str(
            r#"            ;
        builder.build()
    };
    vm.set_output_sink(std::sync::Arc::new(hiko_vm::vm::StdoutOutputSink::default()));
    vm.set_error_sink(std::sync::Arc::new(hiko_vm::vm::StderrOutputSink));
    if let Err(e) = vm.run() {
        eprintln!("error: {}", e.message);
        std::process::exit(1);
    }
}
"#,
        );
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::RunConfig;

    use std::fs;
    use std::path::Path;
    #[cfg(feature = "builtin-filesystem")]
    use std::path::PathBuf;
    #[cfg(feature = "builtin-filesystem")]
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::test_support::compile_native as compile_program;

    #[cfg(feature = "builtin-filesystem")]
    fn temp_dir(name: &str) -> PathBuf {
        let unique = format!(
            "hiko-config-{}-{}-{}",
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
    fn toml_path_literal(path: &Path) -> String {
        path.to_string_lossy().replace('\\', "\\\\")
    }

    fn load_policy_text(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../policies")
            .join(name);
        fs::read_to_string(path).expect("policy file should exist")
    }

    #[test]
    fn generated_limits_keep_distinct_values_and_work_precedence() {
        let config = RunConfig::from_toml("[limits]\nmax_fuel = 1\nmax_work = 2\nmax_heap = 3\nmax_io_bytes = 4\nmax_file_read_bytes = 5\nhttp_timeout_ms = 6\nhttp_connect_timeout_ms = 7").unwrap();
        let source = config.to_rust_source().unwrap();
        assert_eq!(source.matches(".max_work(").count(), 1);
        for setter in [
            ".max_work(2)",
            ".max_heap(3)",
            ".max_io_bytes(4)",
            ".max_file_read_bytes(5)",
            ".http_timeout_ms(6)",
            ".http_connect_timeout_ms(7)",
        ] {
            assert!(source.contains(setter), "missing {setter}");
        }
    }

    #[test]
    fn bulk_join_policy_is_independent_default_off_and_codegen_preserves_storage_limit() {
        let denied = RunConfig::from_toml("").unwrap();
        assert!(!denied.enabled_builtin_names().contains("fiber_await_all"));
        let config = RunConfig::from_toml("[limits]\nmax_join_group_bytes = 12345\n[capabilities.fiber.join_all]\nenabled = true\n").unwrap();
        assert!(config.requires_runtime());
        let enabled = config.enabled_builtin_names();
        assert!(enabled.contains("fiber_await_all"));
        for peer in [
            "spawn",
            "await_process",
            "await_process_result",
            "cancel",
            "wait_any",
        ] {
            assert!(!enabled.contains(peer), "bulk must not imply {peer}");
        }
        let source = config.to_rust_source().unwrap();
        assert!(source.contains(".max_join_group_bytes(12345)"));
        assert!(source.contains(".register_builtin_name(\"fiber_await_all\")"));
        let vm = config.build_vm(compile_program("val x = 0")).unwrap();
        assert_eq!(vm.join_group_budget().limit(), 12345);
        assert_eq!(vm.join_group_budget().used(), 0);
    }

    #[test]
    fn parse_run_config_with_entry_and_filesystem_leaf() {
        let config = RunConfig::from_toml(
            r#"
entry = "scripts/read.hml"

[capabilities.filesystem.read_text]
enabled = true
folders = ["."]
"#,
        )
        .expect("run config should parse");

        assert_eq!(config.entry.as_deref(), Some("scripts/read.hml"));
        let leaf = config
            .capabilities
            .filesystem
            .read_text
            .expect("filesystem read_file config missing");
        assert!(leaf.enabled);
        assert_eq!(leaf.folders, vec![".".to_string()]);
    }

    #[test]
    fn parse_full_builtin_example_config() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/builtins/full-builtin-run-config.example.toml");
        let text = std::fs::read_to_string(path).expect("example config should exist");
        RunConfig::from_toml(&text).expect("full builtin example config should parse");
    }

    /// Diagnostics tell users to "enable [<capability_path>]", so every path in
    /// the builtin metadata must be a run-config leaf that enables that builtin.
    #[test]
    fn every_builtin_capability_path_enables_its_builtin() {
        for meta in hiko_builtin_meta::builtins() {
            let Some(path) = meta.capability_path else {
                continue;
            };
            let source = if path == "capabilities.json_reader" {
                "[capabilities]\njson_reader = true\n".to_owned()
            } else {
                format!("[{path}]\nenabled = true\n")
            };
            let config = RunConfig::from_toml(&source)
                .unwrap_or_else(|err| panic!("{}: [{path}] is rejected: {err}", meta.name));
            assert!(
                config.enabled_builtin_names().contains(meta.name),
                "{}: enabling [{path}] does not enable it",
                meta.name
            );
        }
    }

    #[test]
    fn policy_configs_include_unrestricted_runtime_numeric_builtins() {
        let config = RunConfig::from_toml("").expect("empty config should parse");
        let enabled = config.enabled_builtin_names();
        let rust_source = config.to_rust_source().unwrap();
        let vm = config.build_vm(compile_program("val x = 0")).unwrap();
        let convert = cfg!(feature = "builtin-convert");
        for (name, expected) in [
            ("numeric_int32_min_value", convert),
            ("numeric_word32_add", convert),
            ("numeric_float32_add", convert),
            ("println", false),
        ] {
            assert_eq!(enabled.contains(name), expected, "policy: {name}");
            let registration = format!(".register_builtin_name({name:?})");
            assert_eq!(
                rust_source.contains(&registration),
                expected,
                "source: {name}"
            );
            assert_eq!(vm.get_global(name).is_some(), expected, "VM: {name}");
        }
    }

    #[test]
    fn named_core_policy_preserves_the_core_builtin_surface() {
        let config = RunConfig::from_toml(include_str!("../../../policies/core.policy.toml"))
            .expect("core policy should parse");
        let expected = hiko_builtin_meta::core_builtin_names().collect();
        // Policy leaves can name families omitted from this Cargo build;
        // registration only includes builtins linked into the host.
        let available = config
            .enabled_builtin_names()
            .into_iter()
            .filter(|name| hiko_builtin_meta::builtin_meta(name).is_some())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(available, expected);
    }

    #[test]
    fn rust_source_includes_host_resource_limits() {
        let config = RunConfig::from_toml(
            r#"
[limits]
max_host_resources = 4

[limits.host_resources]
unsupported = 1
other = 2
"#,
        )
        .expect("host resource limits should parse");

        let rust_source = config.to_rust_source().unwrap();
        assert!(rust_source.contains(".max_host_resources(4)"));
        assert!(rust_source.contains(".host_resource_limits(std::collections::HashMap::from(["));
        assert!(rust_source.contains("(\"unsupported\".to_string(), 1usize)"));
        assert!(rust_source.contains("(\"other\".to_string(), 2usize)"));
    }

    #[test]
    fn parse_docs_writer_policy() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../policies/docs-writer.policy.toml");
        let text = std::fs::read_to_string(path).expect("docs writer policy should exist");
        RunConfig::from_toml(&text).expect("docs writer policy should parse");
    }

    #[test]
    fn parse_software_developer_role_policy() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../policies/software-developer-role.policy.toml");
        let text =
            std::fs::read_to_string(path).expect("software developer role policy should exist");
        let config =
            RunConfig::from_toml(&text).expect("software developer role policy should parse");
        assert!(config.requires_runtime());
    }

    #[test]
    fn parse_should_fail_io_policy() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../policies/should-fail-io.policy.toml");
        let text = std::fs::read_to_string(path).expect("should-fail-io policy should exist");
        RunConfig::from_toml(&text).expect("should-fail-io policy should parse");
    }

    #[test]
    fn parse_work_demo_policies() {
        for policy in [
            "work-demo-tight.policy.toml",
            "work-demo-enough.policy.toml",
        ] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../policies")
                .join(policy);
            let text = std::fs::read_to_string(path).expect("work demo policy should exist");
            RunConfig::from_toml(&text).expect("work demo policy should parse");
        }
    }

    #[test]
    fn config_without_process_capabilities_does_not_require_runtime() {
        let config = RunConfig::from_toml(
            r#"
[capabilities.stdio.println]
enabled = true
"#,
        )
        .expect("config should parse");
        assert!(!config.requires_runtime());
    }

    #[cfg(not(all(
        feature = "builtin-filesystem",
        feature = "builtin-exec",
        feature = "builtin-http"
    )))]
    fn assert_missing_import(source: &str, module: &str, feature: &str) {
        use hiko_compile::compiler::{CompileError, Compiler};
        use hiko_syntax::{lexer::Lexer, parser::Parser};

        let tokens = Lexer::new(source, 0).tokenize().expect("lex");
        let program = Parser::new(tokens).parse_program().expect("parse");
        let err = Compiler::compile_with_internal_builtins(program, Default::default())
            .expect_err("unlinked module should be unavailable");
        assert!(
            matches!(&err, CompileError::Codegen(msg)
            if msg.contains(module) && msg.contains(feature)),
            "{err:?}"
        );
    }

    #[test]
    fn docs_policy_allows_writes_inside_docs_and_rejects_outside() {
        let policy = load_policy_text("docs-writer.policy.toml");
        let config = RunConfig::from_toml(&policy).expect("policy should parse");
        let fs = &config.capabilities.filesystem;
        for (leaf, folder) in [
            (&fs.read_text, "."),
            (&fs.write_text, "./docs"),
            (&fs.create_directory, "./docs"),
        ] {
            let leaf = leaf.as_ref().expect("missing filesystem grant");
            assert!(leaf.enabled);
            assert_eq!(leaf.folders, [folder]);
        }
        let err = RunConfig::from_toml(
            "[capabilities.filesystem.write_text]\nenabled = true\nfolders = ['../docs']",
        )
        .expect_err("parent directory in write_text grant");
        assert!(
            err.contains("filesystem folder paths must not contain '..'"),
            "{err}"
        );

        assert!(config.enabled_builtin_names().contains("write_file"));
        let vm = config.build_vm(compile_program("val x = 0")).unwrap();
        let linked = cfg!(feature = "builtin-filesystem");
        assert_eq!(vm.get_global("write_file").is_some(), linked);
        assert_eq!(
            vm.heap().fs_builtin_folders().get("write_file"),
            linked.then_some(&fs.write_text.as_ref().unwrap().folders)
        );

        #[cfg(not(feature = "builtin-filesystem"))]
        assert_missing_import(
            r#"import __Builtin.Filesystem
val _ = BuiltinFilesystem.write_text ("unused", "ok")"#,
            "__Builtin.Filesystem",
            "builtin-filesystem",
        );
        #[cfg(feature = "builtin-filesystem")]
        check_docs_writes(&policy);
    }

    #[cfg(feature = "builtin-filesystem")]
    fn check_docs_writes(policy: &str) {
        let root = temp_dir("docs-policy");
        let docs_dir = root.join("docs");
        fs::create_dir_all(&docs_dir).unwrap();

        // Importing __Builtin.Filesystem binds every member eagerly, so the
        // policy must enable `remove` too; keep it scoped to the docs dir.
        let policy = policy
            .replace(
                "folders = [\"./docs\"]",
                &format!("folders = [\"{}\"]", toml_path_literal(&docs_dir)),
            )
            .replace(
                "folders = [\".\"]",
                &format!("folders = [\"{}\"]", toml_path_literal(&root)),
            )
            + &format!(
                "\n[capabilities.filesystem.remove]\nenabled = true\nfolders = [\"{}\"]\n",
                toml_path_literal(&docs_dir)
            );
        let config = RunConfig::from_toml(&policy).expect("policy should parse");

        let allowed = docs_dir.join("allowed.md");
        let program = compile_program(&format!(
            "import __Builtin.Filesystem\nval _ = BuiltinFilesystem.write_text ({:?}, \"ok\")",
            allowed.to_string_lossy()
        ));
        let mut vm = config.build_vm(program).unwrap();
        vm.run().expect("write under docs should succeed");
        assert_eq!(fs::read_to_string(&allowed).unwrap(), "ok");

        let blocked = root.join("README.md");
        let program = compile_program(&format!(
            "import __Builtin.Filesystem\nval _ = BuiltinFilesystem.write_text ({:?}, \"nope\")",
            blocked.to_string_lossy()
        ));
        let mut vm = config.build_vm(program).unwrap();
        let err = vm.run().expect_err("write outside docs should fail");
        assert!(err.message.contains("outside allowed root"));
        assert!(!blocked.try_exists().unwrap());

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn docs_policy_does_not_expose_exec() {
        let config = RunConfig::from_toml(&load_policy_text("docs-writer.policy.toml"))
            .expect("policy should parse");
        assert!(config.capabilities.exec.run.is_none());
        assert!(!config.enabled_builtin_names().contains("exec"));
        let vm = config.build_vm(compile_program("val x = 0")).unwrap();
        assert!(vm.get_global("exec").is_none());

        let source = r#"import __Builtin.Exec
val _ = BuiltinExec.exec ("echo", [])"#;
        #[cfg(not(feature = "builtin-exec"))]
        assert_missing_import(source, "__Builtin.Exec", "builtin-exec");
        #[cfg(feature = "builtin-exec")]
        {
            let mut vm = config.build_vm(compile_program(source)).unwrap();
            let err = vm.run().expect_err("docs policy should not expose exec");
            assert!(err.message.contains("undefined global: exec"));
        }
    }

    // ureq 3.3.0 consults these six keys even for loopback. Never change the
    // environment of the shared test process or rely on NO_PROXY.
    #[cfg(feature = "builtin-http")]
    fn without_http_proxies(check: fn()) {
        use std::{env, process::Command};

        const KEYS: [&str; 6] = [
            "ALL_PROXY",
            "all_proxy",
            "HTTPS_PROXY",
            "https_proxy",
            "HTTP_PROXY",
            "http_proxy",
        ];
        const CHILD: &str = "HIKO_HTTP_POLICY_CHILD";
        let thread = std::thread::current();
        let name = thread.name().expect("named policy test");
        let args = ["--exact", name, "--format", "pretty"];
        let has_proxy = KEYS.iter().any(|key| env::var_os(key).is_some());
        if let Some(marker) = env::var_os(CHILD) {
            assert_eq!(marker, name);
            assert!(
                env::args_os().skip(1).eq(args),
                "unexpected policy child arguments"
            );
            assert!(!has_proxy, "proxy variable present in policy child");
        }
        if !has_proxy {
            check();
            return;
        }

        let mut child = Command::new(env::current_exe().unwrap());
        for key in KEYS {
            child.env_remove(key);
        }
        let output = child
            .args(args)
            .env(CHILD, name)
            .output()
            .expect("launch policy test");
        assert!(
            output.status.success(),
            "policy child failed: {}",
            output.status
        );
        let stdout = String::from_utf8(output.stdout).unwrap();
        let passed = format!("test {name} ... ok");
        assert_eq!(
            stdout.lines().filter(|line| *line == passed).count(),
            1,
            "expected exactly one passing {name} in child"
        );
    }

    #[test]
    fn software_developer_role_policy_allows_localhost_http_and_rejects_remote_hosts() {
        #[cfg(feature = "builtin-http")]
        without_http_proxies(check_http_policy);
        #[cfg(not(feature = "builtin-http"))]
        check_http_policy();
    }

    fn check_http_policy() {
        let config = RunConfig::from_toml(&load_policy_text("software-developer-role.policy.toml"))
            .expect("policy should parse");
        let client = &config.capabilities.http.client;
        for leaf in [
            &client.get,
            &client.request,
            &client.request_json,
            &client.request_msgpack,
            &client.request_bytes,
        ] {
            let leaf = leaf.as_ref().expect("missing HTTP grant");
            assert!(leaf.enabled);
            assert_eq!(leaf.allowed_hosts, ["127.0.0.1", "localhost"]);
        }
        assert!(config.enabled_builtin_names().contains("http_get"));
        let vm = config.build_vm(compile_program("val x = 0")).unwrap();
        let linked = cfg!(feature = "builtin-http");
        assert_eq!(vm.get_global("http_get").is_some(), linked);
        assert_eq!(
            vm.heap().http_allowed_hosts_by_builtin().get("http_get"),
            linked.then_some(&client.get.as_ref().unwrap().allowed_hosts)
        );

        #[cfg(not(feature = "builtin-http"))]
        assert_missing_import(
            r#"import __Builtin.Http
val response = BuiltinHttp.get "http://unused.invalid/""#,
            "__Builtin.Http",
            "builtin-http",
        );
        #[cfg(feature = "builtin-http")]
        {
            for url in ["http://127.0.0.1/", "http://localhost/"] {
                vm.heap().check_http_host_for("http_get", url).unwrap();
            }
            let err = vm
                .heap()
                .check_http_host_for("http_get", "http://example.com/")
                .unwrap_err();
            assert!(err.contains("not in allowed hosts"), "{err}");
            check_http_requests(&config);
        }
    }

    #[cfg(feature = "builtin-http")]
    fn check_http_requests(config: &RunConfig) {
        use crate::builtins::test_helpers::{heap_string, success};
        use crate::process::ProcessFailure;
        use crate::value::{HeapObject, Value};
        use crate::vm::RunResult;
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind localhost test server");
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept request");
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .expect("write response");
        });

        let program = compile_program(&format!(
            "import __Builtin.Http\nval response = BuiltinHttp.get \"http://127.0.0.1:{port}/\""
        ));
        let mut vm = config.build_vm(program).unwrap();
        vm.run().expect("localhost http should be allowed");
        server.join().unwrap();
        let response = *vm.get_global("response").expect("HTTP response");
        let Value::Heap(tuple) = success(response, vm.heap()) else {
            panic!("expected a response tuple");
        };
        let HeapObject::Tuple(fields) = vm.heap().get(tuple).unwrap() else {
            panic!("expected a response tuple");
        };
        let [Value::Int(200), _, body] = fields.as_slice() else {
            panic!("expected HTTP 200, got {fields:?}");
        };
        assert_eq!(heap_string(*body, vm.heap()), "ok");

        let program = compile_program(
            "import __Builtin.Http\nval response = BuiltinHttp.get \"http://example.com/\"",
        );
        // Exercise shared admission without a backend before permitting a
        // synchronous call. Never service an unexpected I/O request.
        let mut probe = config.build_vm(program.clone()).unwrap();
        probe.set_async_io(true);
        match probe.run_slice(1_000_000) {
            RunResult::Failed(ProcessFailure::RuntimeError(message)) => {
                assert!(
                    message.contains("host 'example.com' not in allowed hosts"),
                    "{message}"
                );
            }
            other => panic!("expected denial before dispatch, got {other:?}"),
        }

        let mut vm = config.build_vm(program).unwrap();
        let err = vm.run().expect_err("remote host should be rejected");
        assert!(
            err.message
                .contains("host 'example.com' not in allowed hosts"),
            "{err:?}"
        );
    }

    #[test]
    fn reject_entry_with_parent_dir_component() {
        let err = RunConfig::from_toml(
            r#"
entry = "../scripts/read.hml"
"#,
        )
        .expect_err("parent dir entry should be rejected");
        assert!(err.contains("must not contain '..'"));
    }

    #[test]
    fn reject_filesystem_folder_with_parent_dir_component() {
        let err = RunConfig::from_toml(
            r#"
[capabilities.filesystem.read_text]
enabled = true
folders = ["../content"]
"#,
        )
        .expect_err("parent dir folders should be rejected");
        assert!(err.contains("must not contain '..'"));
    }
}
