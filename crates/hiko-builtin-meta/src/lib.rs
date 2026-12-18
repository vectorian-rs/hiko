#[cfg(test)]
mod audit_tests;

mod abi;
pub use abi::{
    AbiConstructor, AbiPayload, AbiPrimitive, AbiScalar, AbiValue, BytesError, CharError,
    ClientError, DATATYPE_ABIS, DatatypeAbi, DateError, EnvError, ExecError, ExecIoKind,
    ExecOffset, ExecStatus, ExecStream, FilesystemIoKind, FloatError, HeaderPosition, Int32Error,
    IntError, InvalidRange, JsonError, JsonPosition, JsonReaderError, NativeError, RESULT_ABI,
    RESULT_ERR_TAG, RESULT_OK_TAG, RandomError, ReaderSyntax, RegexError, StdioError, StdioIoKind,
    StringError, SyntaxReason, TimeError, TimeIoKind, TransportCause, Word32Error, WordError,
    canonical_layout_module, datatype_abi, datatype_abi_by_key,
};
mod bytes;
mod convert;
mod date;
mod dict;
mod env;
mod exec;
mod filesystem;
pub use filesystem::FilesystemError;
mod hash;
mod http;
mod internal;
mod json;
mod json_reader;
pub use json_reader::BUILTINS as JSON_READER_BUILTINS;
mod math;
mod native_type;
mod option;
pub use option::{OPTION_DATATYPE, OPTION_NONE_TAG, OPTION_SOME_TAG};
mod path;
mod process;
mod random;
mod regex;
mod signatures;
mod stdio;
mod string;
mod system;
mod testing;
mod time;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinSurface {
    /// Runtime aliases are private to their compiler-owned module, even
    /// when the VM registers them without a capability leaf.
    RuntimeOnly {
        owner: &'static str,
        replacement: &'static str,
    },
    ModuleOnly {
        /// The compiler-owned modules that may name this builtin; shared
        /// primitives (exit, panic) list every module aliasing them.
        owners: &'static [&'static str],
        replacement: &'static str,
    },
}

impl BuiltinSurface {
    /// Only verified compiler-owned source may resolve a raw builtin name.
    pub fn is_owned_by(self, module: &str) -> bool {
        match self {
            Self::RuntimeOnly { owner, .. } => owner == module,
            Self::ModuleOnly { owners, .. } => owners.contains(&module),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinMeta {
    pub name: &'static str,
    pub capability_path: Option<&'static str>,
    pub in_core_default: bool,
    pub surface: BuiltinSurface,
}

// Each constructor is unused in builds that disable every family using it.
#[allow(dead_code)]
impl BuiltinMeta {
    const fn module_only(
        name: &'static str,
        capability_path: &'static str,
        owners: &'static [&'static str],
        replacement: &'static str,
    ) -> Self {
        Self {
            name,
            capability_path: Some(capability_path),
            in_core_default: true,
            surface: BuiltinSurface::ModuleOnly {
                owners,
                replacement,
            },
        }
    }

    /// Module-only builtin outside the core default; a policy enables it, and
    /// only its owning compiler modules may name it.
    const fn module_only_opt_in(
        name: &'static str,
        capability_path: &'static str,
        owners: &'static [&'static str],
        replacement: &'static str,
    ) -> Self {
        Self {
            name,
            capability_path: Some(capability_path),
            in_core_default: false,
            surface: BuiltinSurface::ModuleOnly {
                owners,
                replacement,
            },
        }
    }

    /// Runtime-only builtin gated by a policy leaf of its own.
    const fn runtime_gated(
        name: &'static str,
        capability_path: &'static str,
        owner: &'static str,
        replacement: &'static str,
    ) -> Self {
        Self {
            name,
            capability_path: Some(capability_path),
            in_core_default: true,
            surface: BuiltinSurface::RuntimeOnly { owner, replacement },
        }
    }

    /// Internal alias used by `__Builtin` modules. It has no policy leaf and
    /// is always registered.
    const fn runtime_alias(
        name: &'static str,
        owner: &'static str,
        replacement: &'static str,
    ) -> Self {
        Self {
            name,
            capability_path: None,
            in_core_default: true,
            surface: BuiltinSurface::RuntimeOnly { owner, replacement },
        }
    }
}

pub use internal::{
    INTERNAL_BUILTIN_PACKAGE, InternalBuiltinModule, PROCESS_RUNTIME_TYPES,
    internal_builtin_module, is_internal_builtin_package, runtime_source_type_name,
    runtime_type_arities, runtime_type_owner,
};
pub use native_type::{IntegerDomain, NativeHost, NativeType};
pub use signatures::{
    BuiltinTypeSignature, PROCESS_AWAIT_RESULT_CONSTRUCTORS, PROCESS_AWAIT_RESULT_ERR_TAG,
    PROCESS_AWAIT_RESULT_OK_TAG, PROCESS_JOIN_ERROR_ALREADY_JOINED_TAG,
    PROCESS_JOIN_ERROR_CANCELLED_TAG, PROCESS_JOIN_ERROR_CONSTRUCTORS,
    PROCESS_JOIN_ERROR_FUEL_EXHAUSTED_TAG, PROCESS_JOIN_ERROR_HEAP_LIMIT_TAG,
    PROCESS_JOIN_ERROR_RUNTIME_ERROR_TAG, builtin_type_signature, builtin_type_signatures,
};

const INTEGER_DOMAINS: &[BuiltinMeta] = &[
    BuiltinMeta::runtime_alias(
        "natural_of_int",
        "__Builtin.IntegerDomain",
        "Std.Natural.of_int",
    ),
    BuiltinMeta::runtime_alias(
        "natural_to_int",
        "__Builtin.IntegerDomain",
        "Std.Natural.to_int",
    ),
    BuiltinMeta::runtime_alias(
        "positive_of_int",
        "__Builtin.IntegerDomain",
        "Std.Positive.of_int",
    ),
    BuiltinMeta::runtime_alias(
        "positive_to_natural",
        "__Builtin.IntegerDomain",
        "Std.Positive.to_natural",
    ),
];

/// Guard core results even when a host replaces the implementation. The
/// registry test checks this dispatch table against every native signature.
pub fn builtin_result_domain(name: &str) -> Option<IntegerDomain> {
    match name {
        "natural_of_int"
        | "positive_to_natural"
        | "string_length"
        | "string_byte_length"
        | "bytes_length"
        | "dict_size" => Some(IntegerDomain::Natural),
        "positive_of_int" => Some(IntegerDomain::Positive),
        _ => None,
    }
}

/// Composite returns with constrained fields require the complete native shape.
pub fn nested_result_guard(name: &str) -> bool {
    matches!(name, "json_length" | "rng_int")
}

const BUILTIN_FAMILIES: &[&[BuiltinMeta]] = &[
    #[cfg(feature = "builtin-stdio")]
    stdio::BUILTINS,
    #[cfg(feature = "builtin-convert")]
    convert::BUILTINS,
    #[cfg(feature = "builtin-string")]
    string::BUILTINS,
    #[cfg(feature = "builtin-regex")]
    regex::BUILTINS,
    #[cfg(feature = "builtin-json")]
    json::BUILTINS,
    #[cfg(feature = "builtin-math")]
    math::BUILTINS,
    #[cfg(feature = "builtin-bytes")]
    bytes::BUILTINS,
    #[cfg(feature = "builtin-hash")]
    hash::BUILTINS,
    #[cfg(feature = "builtin-random")]
    random::BUILTINS,
    #[cfg(feature = "builtin-env")]
    env::BUILTINS,
    #[cfg(feature = "builtin-time")]
    time::BUILTINS,
    #[cfg(feature = "builtin-date")]
    date::BUILTINS,
    #[cfg(feature = "builtin-process")]
    process::BUILTINS,
    #[cfg(feature = "builtin-path")]
    path::BUILTINS,
    #[cfg(feature = "builtin-filesystem")]
    filesystem::BUILTINS,
    #[cfg(feature = "builtin-http")]
    http::BUILTINS,
    #[cfg(feature = "builtin-exec")]
    exec::BUILTINS,
    #[cfg(feature = "builtin-system")]
    system::BUILTINS,
    #[cfg(feature = "builtin-testing")]
    testing::BUILTINS,
    #[cfg(feature = "builtin-json-reader")]
    json_reader::BUILTINS,
    #[cfg(feature = "builtin-dict")]
    dict::BUILTINS,
    INTEGER_DOMAINS,
];

/// All builtin families, keyed by Cargo feature or `always` for core bridges.
const ALL_FAMILIES: &[(&str, &[BuiltinMeta])] = &[
    ("always", INTEGER_DOMAINS),
    ("builtin-stdio", stdio::BUILTINS),
    ("builtin-convert", convert::BUILTINS),
    ("builtin-string", string::BUILTINS),
    ("builtin-regex", regex::BUILTINS),
    ("builtin-json", json::BUILTINS),
    ("builtin-json-reader", json_reader::BUILTINS),
    ("builtin-math", math::BUILTINS),
    ("builtin-bytes", bytes::BUILTINS),
    ("builtin-hash", hash::BUILTINS),
    ("builtin-random", random::BUILTINS),
    ("builtin-dict", dict::BUILTINS),
    ("builtin-env", env::BUILTINS),
    ("builtin-time", time::BUILTINS),
    ("builtin-date", date::BUILTINS),
    ("builtin-process", process::BUILTINS),
    ("builtin-path", path::BUILTINS),
    ("builtin-filesystem", filesystem::BUILTINS),
    ("builtin-http", http::BUILTINS),
    ("builtin-exec", exec::BUILTINS),
    ("builtin-system", system::BUILTINS),
    ("builtin-testing", testing::BUILTINS),
];

/// Number of core slots a generated host may need, regardless of this build's features.
pub fn all_builtin_count() -> usize {
    ALL_FAMILIES.iter().map(|(_, family)| family.len()).sum()
}

pub fn builtins() -> impl Iterator<Item = &'static BuiltinMeta> {
    BUILTIN_FAMILIES.iter().flat_map(|family| family.iter())
}

pub fn builtin_meta(name: &str) -> Option<&'static BuiltinMeta> {
    builtins().find(|meta| meta.name == name)
}

/// The Cargo feature that provides `name` when this build leaves it out, so
/// errors can say why a known builtin is unbound.
pub fn missing_builtin_feature(name: &str) -> Option<&'static str> {
    if builtin_meta(name).is_some() {
        return None;
    }
    ALL_FAMILIES
        .iter()
        .find(|(_, family)| family.iter().any(|meta| meta.name == name))
        .map(|(feature, _)| *feature)
}

/// Policy syntax for an availability diagnostic; legacy leaf wording is stable.
pub fn capability_enable_hint(path: &str) -> String {
    if path == "capabilities.json_reader" {
        "set capabilities.json_reader = true".into()
    } else {
        format!("enable [{path}]")
    }
}

pub fn capability_path_for_builtin(name: &str) -> Option<&'static str> {
    builtin_meta(name).and_then(|meta| meta.capability_path)
}

pub fn core_builtin_names() -> impl Iterator<Item = &'static str> {
    builtins()
        .filter(|meta| meta.in_core_default)
        .map(|meta| meta.name)
}

pub fn unrestricted_runtime_builtin_names() -> impl Iterator<Item = &'static str> {
    builtins()
        .filter(|meta| {
            meta.in_core_default
                && matches!(meta.surface, BuiltinSurface::RuntimeOnly { .. })
                && meta.capability_path.is_none()
        })
        .map(|meta| meta.name)
}
