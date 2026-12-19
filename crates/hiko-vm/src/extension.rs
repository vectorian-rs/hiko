//! Extensions: builtins, opaque types and Hiko modules defined outside the
//! core, such as the providers under `extensions/`.
//!
//! An [`Extension`] is a static description. A host links the extension
//! crates it wants, and a run config turns one on with an
//! `[extensions.<name>]` table, which [`Extension::configure`] turns into the
//! extension's state. An extension without a table is not registered: the
//! compiler does not know its builtins or modules, and the VM does not
//! register its functions.
//!
//! See `docs/architecture/extensions.md`.

pub mod provider;
use std::any::Any;
use std::collections::HashSet;
use std::fmt;
use std::sync::{Arc, Mutex};

use hiko_builtin_meta::BuiltinTypeSignature;
use hiko_compile::compiler::{ExtensionProvenance, ExtensionRequires, ExtensionSurface};

use crate::budget::{BudgetSlot, SharedBudget};
use crate::heap::Heap;
use crate::sendable::SendableValue;
use crate::value::{BuiltinFn, Value};

/// An ASCII Rust/Hiko identifier: a letter or `_` first, not `_` alone.
pub fn is_identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name != "_"
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// One provider-owned export shared by the driver and generated hosts.
/// Declare this with [`export_provider!`](crate::export_provider) in the library root.
pub struct ProviderExport {
    /// Original static: reject copies with a substituted path or extension.
    #[doc(hidden)]
    pub declaration: &'static ProviderExport,
    pub package: &'static str,
    pub path: &'static str,
    pub extension: &'static Extension,
    pub validate_config: fn(&toml::Value) -> Result<(), String>,
    pub features: &'static [(&'static str, bool)],
}

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "typeof", "unsized", "virtual", "yield", "try", "gen",
];

const CARGO_RESERVED: &[&str] = &[
    "build",
    "deps",
    "examples",
    "incremental",
    "test",
    "doc",
    "std",
    "core",
    "alloc",
    "proc_macro",
    "proc-macro",
];

/// Names reserved by Rust or Cargo in generated artifacts.
pub fn reserved_package(name: &str) -> bool {
    RUST_KEYWORDS.contains(&name) || CARGO_RESERVED.contains(&name)
}

/// Provider package (hyphens normalized) or library name usable by a generated host.
pub fn valid_provider_name(name: &str) -> bool {
    is_identifier(name)
        && !reserved_package(name)
        && !matches!(name, "hiko_compile" | "hiko_syntax" | "hiko_vm")
}

/// Generated hosts compare the Hiko signature and dispatch mode, not Rust function pointers.
#[doc(hidden)]
pub type BuiltinRegistration = (&'static str, &'static [&'static str], &'static str, bool);

impl ProviderExport {
    #[doc(hidden)]
    pub fn builtin_registrations(&self) -> impl Iterator<Item = BuiltinRegistration> {
        self.extension.builtins.iter().map(|b| {
            (
                b.name,
                b.signature.vars,
                b.signature.ty,
                matches!(b.func, ExtensionFn::Async(_)),
            )
        })
    }

    // Source emission references the static directly. Only a crate-root
    // declaration is guaranteed reachable without a private module path.
    pub(crate) fn export_crate(&self) -> Result<&'static str, String> {
        let (krate, symbol) = self
            .path
            .strip_prefix("::")
            .and_then(|path| path.split_once("::"))
            .unwrap_or_default();
        if !std::ptr::eq(self, self.declaration)
            || !valid_provider_name(krate)
            || !is_identifier(symbol)
            || RUST_KEYWORDS.contains(&symbol)
        {
            return Err(format!(
                "invalid host registration for extension '{}': declare the provider export in the library root",
                self.extension.name
            ));
        }
        Ok(krate)
    }

    /// Check a selected table without creating provider state.
    pub fn validate_table(&self, host: NativeHost, table: &toml::Value) -> Result<(), String> {
        host.require_trusted()?;
        check_table(self.extension.name, table)?;
        (self.validate_config)(table)
            .map_err(|e| format!("extensions.{}: {e}", self.extension.name))
    }
}

/// Bind the export path at the definition, not at the host call site. List
/// every provider feature so that Cargo's actual selection is captured here.
#[macro_export]
macro_rules! export_provider {
    ($name:ident, $extension:path, $validate:path, [$($feature:literal),* $(,)?]) => {
        pub static $name: $crate::extension::ProviderExport = $crate::extension::ProviderExport {
            declaration: &$name,
            package: env!("CARGO_PKG_NAME"),
            path: concat!("::", module_path!(), "::", stringify!($name)),
            extension: &$extension,
            validate_config: $validate,
            features: &[$(($feature, cfg!(feature = $feature))),*],
        };
    };
}

/// Rust host authority, never deserialized from a script or policy. These
/// limits apply to native builtin invocations, not arbitrary Rust activity.
#[derive(Clone, Copy, Debug, Default)]
pub enum NativeHost {
    #[default]
    Deny,
    Trusted {
        max_live_calls: u64,
        max_calls: u64,
    },
}

const DENIED: &str = "native callbacks require a trusted Rust host";

impl NativeHost {
    pub fn require_trusted(self) -> Result<(), String> {
        match self {
            Self::Deny => Err(DENIED.into()),
            Self::Trusted { .. } => Ok(()),
        }
    }

    pub(crate) fn budgets(self) -> Option<NativeBudgets> {
        match self {
            Self::Deny => None,
            Self::Trusted {
                max_live_calls,
                max_calls,
            } => Some(NativeBudgets {
                live: SharedBudget::new(max_live_calls),
                calls: SharedBudget::new(max_calls),
            }),
        }
    }
}

/// Shared even if a child makes its own copy of the builtin table.
#[derive(Clone)]
pub(crate) struct NativeBudgets {
    live: Arc<SharedBudget>,
    calls: Arc<SharedBudget>,
}

impl NativeBudgets {
    pub(crate) fn require(budgets: Option<&Self>) -> Result<&Self, String> {
        budgets.ok_or_else(|| DENIED.into())
    }

    pub(crate) fn admit(&self, heap: &mut Heap) -> Result<BudgetSlot, String> {
        let slot =
            BudgetSlot::acquire(&self.live).map_err(|_| "native live call limit exceeded")?;
        self.calls
            .try_charge(1)
            .map_err(|_| "native call budget exceeded")?;
        if let Err(error) = heap.charge_host_work(1) {
            // Nothing has entered Rust yet. Once admitted, even preparation
            // failure or cancellation consumes the call and host work.
            self.calls.refund(1);
            return Err(error);
        }
        Ok(slot)
    }
}

/// What [`Extension::configure`] returns, and what builtins read back with
/// [`Heap::extension_state`]. Child processes share it.
pub type ExtensionState = Arc<dyn Any + Send + Sync>;

/// Work an async builtin hands to the I/O pool. It runs off the VM thread,
/// so it gets no heap; it returns plain data.
pub type AsyncJob = Box<dyn FnOnce(&provider::JobContext) -> Result<SendableValue, String> + Send>;

/// The VM-thread half of an async builtin: check the arguments and the
/// policy, then return the job to run.
pub type AsyncBuiltinFn = fn(&[Value], &mut Heap) -> Result<AsyncJob, String>;

#[derive(Clone, Copy)]
pub enum ExtensionFn {
    /// Runs on the VM thread, like a core builtin.
    Sync(BuiltinFn),
    /// Prepares a job that runs on the I/O pool when the VM runs under the
    /// threaded runtime, and inline otherwise.
    Async(AsyncBuiltinFn),
}

#[derive(Clone, Copy)]
pub struct ExtensionBuiltin {
    pub name: &'static str,
    /// Hiko type, in the same syntax as core builtin signatures. It may name
    /// the extension's opaque types.
    pub signature: BuiltinTypeSignature,
    pub func: ExtensionFn,
}

pub struct Extension {
    /// Name of the run-config table, `[extensions.<name>]`, and of the
    /// state in the heap.
    pub name: &'static str,
    /// Opaque types, such as `example_client`.
    pub types: &'static [&'static str],
    pub builtins: &'static [ExtensionBuiltin],
    /// Hiko modules by import name, such as `("Example.Client", source)`.
    pub modules: &'static [(&'static str, &'static str)],
    /// Library modules those modules import directly, such as
    /// `"Std.Result"`. They come from the project's lockfile like any named
    /// import. When one of the extension's modules imports one that is not
    /// pinned, or one not listed here, compiling fails with an error naming
    /// the module and the extension.
    pub requires: &'static [&'static str],
    /// Turn the run-config table into the extension's state. An error stops
    /// the VM from being built.
    pub configure: fn(&toml::Value) -> Result<ExtensionState, String>,
}

pub(crate) fn check_table(name: &str, value: &toml::Value) -> Result<(), String> {
    if !value.is_table() {
        return Err(format!("extensions.{name}: expected a table"));
    }
    Ok(())
}

pub(crate) const TOO_MANY_BUILTINS: &str = "too many builtins for the VM's 16-bit builtin table";

// Builder core grants may follow native registration, and generated hosts use
// builtin-all. Reserve space for every family before accepting host callbacks.
pub(crate) fn check_builtin_capacity<'a>(
    raw: usize,
    extensions: impl IntoIterator<Item = &'a Extension>,
) -> Result<(), String> {
    let mut remaining = usize::from(u16::MAX) + 1 - hiko_builtin_meta::all_builtin_count();
    remaining = remaining.checked_sub(raw).ok_or(TOO_MANY_BUILTINS)?;
    for extension in extensions {
        remaining = remaining
            .checked_sub(extension.builtins.len())
            .ok_or(TOO_MANY_BUILTINS)?;
    }
    Ok(())
}

impl Extension {
    /// What keeps `requires` in step with the sources: the imports in the
    /// extension's modules, at any depth, that are neither its own modules
    /// nor listed in `requires`, as `"<module> imports <name>"`, and every
    /// `use`, as `"<module> uses <path>; an extension module cannot use a
    /// file"`. The compiler refuses both; each extension's tests assert this
    /// is empty, so those errors cannot reach a user. It reads tokens, so an
    /// import in a `let` is seen like any other.
    pub fn undeclared_imports(&self) -> Result<Vec<String>, String> {
        use hiko_syntax::token::TokenKind;
        let declared = self.declared_imports();
        let mut undeclared = Vec::new();
        for (module, source) in self.modules {
            let tokens = hiko_syntax::lexer::Lexer::new(source, 0)
                .tokenize()
                .map_err(|e| format!("{module}: {}", e.message))?;
            let kinds: Vec<_> = tokens.iter().map(|t| &t.kind).collect();
            for (i, kind) in kinds.iter().enumerate() {
                match (kind, &kinds[i + 1..]) {
                    (
                        TokenKind::Import,
                        [
                            TokenKind::Ident(package) | TokenKind::UpperIdent(package),
                            rest @ ..,
                        ],
                    ) => {
                        let mut import = package.to_string();
                        let mut path = rest;
                        while let [TokenKind::Dot, TokenKind::UpperIdent(part), tail @ ..] = path {
                            import.push('.');
                            import.push_str(part);
                            path = tail;
                        }
                        if !declared(module, &import) {
                            undeclared.push(format!("{module} imports {import}"));
                        }
                    }
                    (TokenKind::Use, [TokenKind::StringLit(path), ..]) => undeclared.push(format!(
                        "{module} uses {path}; an extension module cannot use a file"
                    )),
                    _ => {}
                }
            }
        }
        Ok(undeclared)
    }

    // Like the compiler, interpret Proj relative to the importing module's
    // package, not the extension name or the consuming project.
    fn declared_imports(&self) -> impl Fn(&str, &str) -> bool {
        let own: HashSet<_> = self.modules.iter().map(|(name, _)| *name).collect();
        let required: HashSet<_> = self.requires.iter().copied().collect();
        move |module, import| {
            if let Some(path) = import.strip_prefix("Proj.") {
                return module.split_once('.').is_some_and(|(package, _)| {
                    own.contains(format!("{package}.{path}").as_str())
                });
            }
            own.contains(import) || required.contains(import)
        }
    }

    /// Validate the linked exports both at generation and in the built host.
    /// Check signatures against the owner's types alone as well as collisions
    /// across the complete registry. No provider callbacks run here.
    pub fn validate_linked(extensions: &[&Extension]) -> Result<(), String> {
        Self::validate_additions(extensions, 0, 0)
    }

    // Only the immutable declarations in the prepared prefix have been checked.
    // Capacity and the combined compiler namespace always cover the entire list.
    pub(crate) fn validate_additions(
        extensions: &[&Extension],
        prepared: usize,
        raw: usize,
    ) -> Result<(), String> {
        use hiko_syntax::ast::DeclKind;
        check_builtin_capacity(raw, extensions.iter().copied())?;
        let (checked, additions) = extensions.split_at(prepared);
        let mut names: HashSet<_> = checked.iter().map(|ext| ext.name).collect();
        for extension in additions {
            if !names.insert(extension.name) {
                return Err(format!("duplicate extension '{}'", extension.name));
            }
            // The extension name is an opaque TOML key, not Hiko source.
            if extension.name.trim().is_empty() || extension.name.chars().any(char::is_control) {
                return Err(format!("invalid extension name {:?}", extension.name));
            }
            for name in extension
                .types
                .iter()
                .copied()
                .chain(extension.builtins.iter().map(|b| b.name))
            {
                if !is_identifier(name)
                    || hiko_syntax::token::TokenKind::keyword_from_str(name).is_some()
                {
                    return Err(format!("invalid extension identifier '{name}'"));
                }
            }
            // Generated hosts enable builtin-all. A disabled family still owns its names.
            for builtin in extension.builtins {
                if let Some(sig) = provider::signature(builtin.name)
                    && (builtin.signature.ty != sig
                        || !builtin.signature.vars.is_empty()
                        || !matches!(builtin.func, ExtensionFn::Async(_))
                        || !builtin.name.starts_with(&format!("{}_", extension.name)))
                {
                    return Err(format!("invalid provider schema for {}", builtin.name));
                }
                if builtin.name.starts_with(|c: char| c.is_ascii_uppercase()) {
                    return Err(format!(
                        "invalid extension builtin '{}': expected a value name, not a constructor",
                        builtin.name
                    ));
                }
                if hiko_builtin_meta::missing_builtin_feature(builtin.name).is_some() {
                    return Err(format!(
                        "extension builtin '{}' is already defined",
                        builtin.name
                    ));
                }
            }
            // Inventory and unsealed generation may never import the module.
            // Check syntax here without resolving any project dependencies.
            for name in extension
                .modules
                .iter()
                .map(|(name, _)| name)
                .chain(extension.requires)
            {
                if !name.split('.').all(is_identifier) {
                    return Err(format!("invalid extension module name '{name}'"));
                }
            }
            let declared = extension.declared_imports();
            for (name, source) in extension.modules {
                let diagnostic = |kind: &str, span: hiko_syntax::span::Span, message: String| {
                    let (line, column) =
                        hiko_compile::compiler::source_location(source, span.start as usize);
                    format!(
                        "{kind} error in '{name}' at line {line}, column {column} (bytes {}..{}): {message}",
                        span.start, span.end
                    )
                };
                let tokens = hiko_syntax::lexer::Lexer::new(source, 0)
                    .tokenize()
                    .map_err(|e| diagnostic("lex", e.span, e.message))?;
                let program = hiko_syntax::parser::Parser::new(tokens)
                    .parse_program()
                    .map_err(|e| diagnostic("parse", e.span, e.message))?;
                let mut missing = Vec::new();
                for decl in &program.decls {
                    if let DeclKind::Import(id) | DeclKind::ImportWithNames(id, _) = &decl.kind {
                        let import = program.interner.resolve(*id);
                        if !declared(name, import) {
                            missing.push(format!("{name} imports {import}"));
                        }
                    }
                }
                if !missing.is_empty() {
                    return Err(format!(
                        "extension '{}': undeclared imports or file access: {}; check requires",
                        extension.name,
                        missing.join(", ")
                    ));
                }
            }
            if extensions.len() > 1 {
                Self::compile_surface(&[extension]).validate()?;
            }
        }
        if !extensions.is_empty() {
            Self::compile_surface(extensions).validate()?;
        }
        Ok(())
    }

    /// What `extensions` add to the compiler.
    pub fn compile_surface(extensions: &[&Extension]) -> ExtensionSurface {
        let mut surface = ExtensionSurface::default();
        for extension in extensions {
            surface.types.extend_from_slice(extension.types);
            surface.builtins.extend(
                extension
                    .builtins
                    .iter()
                    .map(|builtin| (builtin.name, builtin.signature)),
            );
            surface.modules.extend_from_slice(extension.modules);
            surface.provenance.push(ExtensionProvenance {
                extension: extension.name,
                types: extension.types.to_vec(),
                builtins: extension
                    .builtins
                    .iter()
                    .map(|builtin| builtin.name)
                    .collect(),
            });
            surface.requires.push(ExtensionRequires {
                extension: extension.name,
                modules: extension.modules,
                imports: extension.requires,
            });
        }
        surface
    }
}

impl fmt::Debug for Extension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Extension")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// An [`AsyncJob`] inside an I/O request. It runs once; the request may be
/// cloned, but only one clone gets the job.
#[derive(Clone)]
pub struct ExtensionJob {
    pub builtin: Arc<str>,
    context: provider::JobContext,
    job: Arc<Mutex<Option<(AsyncJob, BudgetSlot)>>>,
}

impl ExtensionJob {
    pub(crate) fn new(
        builtin: Arc<str>,
        job: AsyncJob,
        slot: BudgetSlot,
        context: provider::JobContext,
    ) -> Self {
        Self {
            context,
            builtin,
            job: Arc::new(Mutex::new(Some((job, slot)))),
        }
    }

    fn take(&self) -> Option<(AsyncJob, BudgetSlot)> {
        self.job.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    pub(crate) fn cancel_before_dispatch(&self) {
        self.context.cancel();
        drop(self.take());
    }

    pub fn run(&self) -> Result<SendableValue, String> {
        // Move both out of the shared request. Clones cannot retain a
        // completed slot or revoke one owned by the executing worker.
        let (job, _slot) = self
            .take()
            .ok_or_else(|| format!("{}: job already ran", self.builtin))?;
        self.context.check()?;
        let value = job(&self.context)?;
        // Ordinary native callbacks may still complete after cancellation;
        // their waiting process discards that completion. Provider adapters
        // must never publish a late outcome, even to the backend.
        if provider::signature(&self.builtin).is_some() {
            self.context.check()?;
            provider::validate(&self.builtin, &value)?;
            self.context.check()?;
        }
        Ok(value)
    }

    pub(crate) fn estimated_io(&self, value: &SendableValue) -> u64 {
        if provider::signature(&self.builtin).is_some() && self.builtin.starts_with("github_") {
            0
        } else {
            value.estimated_bytes() as u64
        }
    }
}

impl fmt::Debug for ExtensionJob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ExtensionJob({})", self.builtin)
    }
}
