use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use hiko_builtin_meta::{
    InternalBuiltinModule, internal_builtin_module, is_internal_builtin_package,
};
#[cfg(any(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
use hiko_common::blake3_hex;
use hiko_syntax::ast::*;
use hiko_syntax::intern::{StringInterner, Symbol};
use hiko_syntax::lexer::Lexer;
use hiko_syntax::parser::Parser;
use hiko_syntax::span::Span;
use hiko_syntax::token::{Token, TokenKind};
use hiko_types::infer::{CodegenFacts, InferCtx, SourceInterface, SourceNames, TypeError};
use serde::Deserialize;

use crate::chunk::{Chunk, CompiledProgram, Constant, FunctionProto};
use crate::op::{
    HANDLER_CLAUSE_PROVIDER, Op, REC_CAPTURE_GROUP, REC_CAPTURE_LOCAL, REC_CAPTURE_UPVALUE,
};
use crate::package::PackageOwner;

/// Overrides for resolving named imports listed in `hiko.lock.toml`.
///
/// The defaults match the CLI: modules come from the configured local cache.
/// Compilation never downloads or writes modules; use explicit `hiko install`
/// to populate/repair the cache. Every source must match its locked BLAKE3 hash.
#[derive(Debug, Clone, Default)]
pub struct ModuleLoaderOptions {
    /// Module cache directory. `None` uses the manifest's `[defaults]
    /// lib_cache` (relative to `hiko.toml`), else `$HOME/.hiko/lib-cache`.
    pub cache_dir: Option<PathBuf>,
    /// Local package directory checked before the cache.
    /// A module `Pkg.Mod` locked at version `V` is read from
    /// `<root>/Pkg-vV/modules/Mod.hml` if that file exists (the layout of the
    /// repository's `libraries/` directory). A hash mismatch is an error.
    pub local_package_root: Option<PathBuf>,
    /// Optional host package bytes, selected only for matching project pins.
    pub bundled: Option<Arc<std::sync::LazyLock<crate::package::ModuleCatalog>>>,
    /// Types, builtins and modules contributed by extensions.
    pub extensions: ExtensionSurface,
    /// Sealed library sources replace runtime lockfile and cache lookup.
    /// Selected providers still supply their own modules.
    pub embedded: Option<&'static EmbeddedSources>,
}

/// What extensions add to the compiler: opaque types, builtin signatures,
/// and Hiko modules resolved by import name before the lockfile.
#[derive(Debug, Clone, Default)]
pub struct ExtensionSurface {
    pub types: Vec<&'static str>,
    pub builtins: Vec<(&'static str, hiko_builtin_meta::BuiltinTypeSignature)>,
    /// `(import name, source)`, such as `("Example.Issue", "structure ...")`.
    pub modules: Vec<(&'static str, &'static str)>,
    /// Library modules that extension modules import, per extension.
    pub requires: Vec<ExtensionRequires>,
    /// Explicit native member ownership, supplied by the registering host.
    /// Missing ownership never grants a synthetic module the ambient basis.
    pub provenance: Vec<ExtensionProvenance>,
}

#[derive(Debug, Clone)]
pub struct ExtensionProvenance {
    pub extension: &'static str,
    pub types: Vec<&'static str>,
    pub builtins: Vec<&'static str>,
}

/// The library modules, such as `Std.Result`, that one extension's modules
/// may import. They resolve like any named import, through the project's
/// lockfile or a sealed artifact's embedded sources. While an extension
/// module is compiled, each library module it imports directly must be listed
/// here, and one that is not available fails with an error naming the module
/// and the extension. A library module's own imports are not checked.
#[derive(Debug, Clone, Copy)]
pub struct ExtensionRequires {
    pub extension: &'static str,
    /// The extension's own module import names.
    pub modules: &'static [(&'static str, &'static str)],
    pub imports: &'static [&'static str],
}

impl ExtensionSurface {
    /// Check the provider namespace and native basis without a script.
    pub fn validate(&self) -> Result<(), String> {
        self.package_providers().map_err(codegen_message)?;
        self.bind_basis(&mut InferCtx::new())
    }

    fn bind_basis(&self, basis: &mut InferCtx) -> Result<(), String> {
        for ty in &self.types {
            basis.add_opaque_type(ty)?;
        }
        for (name, signature) in &self.builtins {
            basis.bind_extension_builtin(name, *signature)?;
        }
        Ok(())
    }

    fn package_providers(&self) -> Result<HashMap<&str, &str>, CompileError> {
        let mut extensions = HashMap::new();
        let mut extension_modules = HashSet::new();
        let mut owners = HashMap::new();
        for requires in &self.requires {
            for &(module, _) in requires.modules {
                owners.entry(module).or_insert(requires.extension);
            }
        }
        for (name, _) in &self.modules {
            if !extension_modules.insert(name) {
                return Err(CompileError::codegen(format!(
                    "duplicate extension module {name}"
                )));
            }
            let (package, _) = split_import_name(name)?;
            crate::package::validate_package_name(package)?;
            let provider = owners.get(name).copied().unwrap_or(package);
            if let Some(previous) = extensions.insert(package, provider)
                && previous != provider
            {
                return Err(CompileError::codegen(format!(
                    "package name {package} collides between extensions {previous} and {provider}"
                )));
            }
        }
        // A library requirement must not silently resolve to a linked provider.
        for requires in &self.requires {
            for import in requires.imports {
                let package = crate::package::extension_requirement(import)?;
                if let Some(&owner) = extensions.get(package)
                    && (owner != requires.extension || !extension_modules.contains(import))
                {
                    return Err(CompileError::codegen(format!(
                        "extension '{}' requires {import}, but package {package} belongs to extension '{owner}'; list only library dependencies in requires",
                        requires.extension
                    )));
                }
            }
        }
        Ok(extensions)
    }

    fn module(&self, import_name: &str) -> Option<(&'static str, &'static str)> {
        self.modules
            .iter()
            .find(|(name, _)| *name == import_name)
            .copied()
    }

    fn requires_for(&self, module: &str) -> Option<ExtensionRequires> {
        self.requires
            .iter()
            .find(|r| r.modules.iter().any(|(name, _)| *name == module))
            .copied()
    }

    fn has_builtin(&self, name: &str) -> bool {
        self.builtins.iter().any(|(builtin, _)| *builtin == name)
    }
}

/// Script-owned sources, never library packages or provider modules.
#[cfg(feature = "loader-embedded")]
#[derive(Debug)]
pub struct EmbeddedProject {
    pub modules: &'static [EmbeddedProjectModule],
}

#[cfg(feature = "loader-embedded")]
#[derive(Debug, Clone, Copy)]
pub struct EmbeddedProjectModule {
    pub import_name: &'static str,
    pub source: &'static str,
    pub blake3: &'static str,
}

/// Exact project bytes consumed by the compiler during script discovery.
#[cfg(feature = "loader-embedded")]
#[derive(Debug)]
pub struct ProjectSource {
    pub import_name: String,
    pub source: String,
    pub blake3: String,
}

/// Sources compiled into a sealed `build-vm` artifact (#59).
///
/// Locked library imports resolve only from `modules`, each checked against its
/// BLAKE3 hash when it is loaded.
#[derive(Debug)]
pub struct EmbeddedSources {
    pub modules: &'static [EmbeddedModule],
}

/// The path of the first `use` in `tokens`, wherever it sits.
fn first_use_path(tokens: &[Token]) -> Option<&str> {
    tokens
        .windows(2)
        .find_map(|pair| match (&pair[0].kind, &pair[1].kind) {
            (TokenKind::Use, TokenKind::StringLit(path)) => Some(path.as_str()),
            _ => None,
        })
}

fn remote_use_refused(path: &str) -> CompileError {
    CompileError::codegen(format!(
        "local use '{path}' is not allowed in a remote module; use a named import instead"
    ))
}

/// A locked module's verified source, from [`Compiler::locked_module_sources`].
#[derive(Debug, Clone)]
pub struct LockedModuleSource {
    /// Locked package provenance, preserved independently of transport.
    pub owner: PackageOwner,
    /// Explicit dependency authority from the reviewed lock entry.
    pub dependencies: Vec<String>,
    pub import_name: String,
    /// The lockfile hash, as written there.
    pub blake3: String,
    /// The same hash normalized as the loader compares it: 64 lower-case hex
    /// digits, which `source` has been verified against.
    pub digest: String,
    pub source: String,
}

/// A locked module in a sealed artifact.
#[derive(Debug)]
pub struct EmbeddedModule {
    /// Import name, such as `Std.List`.
    pub import_name: &'static str,
    /// Locked provenance and dependency authority, never inferred from bytes.
    pub version: &'static str,
    pub base_url: &'static str,
    pub dependencies: &'static [&'static str],
    /// Lockfile hash, `blake3:<hex>` or `<hex>`.
    pub blake3: &'static str,
    pub source: &'static str,
}

#[derive(Debug)]
pub enum CompileError {
    Type(TypeError),
    Codegen(String),
}

impl From<TypeError> for CompileError {
    fn from(e: TypeError) -> Self {
        CompileError::Type(e)
    }
}

impl CompileError {
    pub(crate) fn codegen(msg: impl Into<String>) -> Self {
        CompileError::Codegen(msg.into())
    }
}

/// How a project gets a package: the end of every error whose fix is to
/// declare and install it.
#[cfg(feature = "loader-integrity-blake3")]
const PACKAGE_ENTRY_AND_INSTALL: &str =
    "with its version and registry (see docs/language/imports.md), then run 'hiko install'";

/// The fix for a lockfile that disagrees with hiko.toml. Never the fix for a
/// hash failure: install would replace the pin that caught it.
#[cfg(feature = "loader-integrity-blake3")]
const INSTALL_REWRITES_LOCKFILE: &str =
    "run 'hiko install', which fetches the modules and rewrites the lockfile from hiko.toml";

/// The fix for a module file that does not read.
#[cfg(feature = "loader-integrity-blake3")]
const REPAIR_MODULE_FILE: &str = "repair or remove that file";

/// Explicit recovery for missing or corrupt cached modules. Compilation never
/// removes a bad entry, fetches its replacement, or writes the cache.
#[cfg(feature = "loader-integrity-blake3")]
const INSTALL_MODULE_CACHE: &str = "run 'hiko install' to populate or repair the module cache";

/// The fix for a module that fails its lockfile hash.
#[cfg(feature = "loader-integrity-blake3")]
const HASH_DIFFERS_FROM_PIN: &str = "the source differs from the lockfile's pin, so find out why at the registry before 'hiko install' replaces the pin";

#[cfg(feature = "loader-integrity-blake3")]
fn declare_package_fix(package: &str) -> String {
    format!("if hiko.toml does not declare {package}, add it {PACKAGE_ENTRY_AND_INSTALL}")
}

/// `importer`, as an error about an extension module names it.
fn extension_module(requires: &ExtensionRequires, importer: &str) -> String {
    format!("module {importer} of extension '{}'", requires.extension)
}

/// `error` as text for a user: the message of a loader error.
pub fn codegen_message(error: CompileError) -> String {
    match error {
        CompileError::Codegen(message) => message,
        other => format!("{other:?}"),
    }
}

/// `error` from loading `import`; when `extension`'s module imported it, the
/// error names that module and ends in `fix`.
#[cfg(any(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
fn in_extension_module(
    extension: Option<(ExtensionRequires, &'static str)>,
    import: &str,
    fix: &str,
    error: CompileError,
) -> CompileError {
    match extension {
        Some((requires, importer)) => CompileError::codegen(format!(
            "{} needs {import}: {}{}{fix}",
            extension_module(&requires, importer),
            codegen_message(error),
            if fix.is_empty() { "" } else { "; " }
        )),
        None => error,
    }
}

/// The fix for a loader error, when the module being loaded needs `package`.
#[cfg(feature = "loader-integrity-blake3")]
fn loader_error_fix(package: Option<&str>) -> String {
    package
        .map(|package| format!("; {}", declare_package_fix(package)))
        .unwrap_or_default()
}

/// Why a `hiko.toml` or a lockfile did not parse: line, column and reason. A
/// path can reach any file, so this leaves out the source line that
/// `toml::de::Error` prints.
pub fn toml_error_text(error: &toml::de::Error, source: &str) -> String {
    let Some(span) = error.span() else {
        return error.message().to_string();
    };
    let (line, column) = source_location(source, span.start);
    format!("line {line}, column {column}: {}", error.message())
}

/// One-based line and character column for a diagnostic byte offset.
pub fn source_location(source: &str, offset: usize) -> (usize, usize) {
    let before = &source.as_bytes()[..offset.min(source.len())];
    let line_start = before
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |i| i + 1);
    let line = before.iter().filter(|b| **b == b'\n').count() + 1;
    let column = String::from_utf8_lossy(&before[line_start..])
        .chars()
        .count()
        + 1;
    (line, column)
}

/// The lockfile of the project whose manifest is `manifest_path`: `lockfile`,
/// relative to the manifest, else `hiko.lock.toml` next to it. A path that
/// leaves the manifest's directory is an error, whether or not it exists yet.
pub fn bounded_lockfile_path(
    manifest_path: &Path,
    lockfile: Option<&str>,
) -> Result<PathBuf, String> {
    bounded_project_path(
        manifest_path,
        "lockfile",
        lockfile.unwrap_or("hiko.lock.toml"),
    )
}

/// Resolve a project-owned file while confining existing ancestors and symlinks
/// to the manifest directory. Missing files inside that directory are allowed.
pub fn bounded_project_path(
    manifest_path: &Path,
    kind: &str,
    value: &str,
) -> Result<PathBuf, String> {
    let dir = manifest_path.parent().unwrap_or_else(|| Path::new("."));
    // `--config hiko.toml` has an empty parent.
    let root = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let root = std::fs::canonicalize(root).map_err(|e| {
        format!(
            "cannot resolve the directory of project manifest '{}': {e}",
            manifest_path.display()
        )
    })?;
    let outside = || {
        format!(
            "project manifest '{}' sets {kind} to '{value}', which is outside its directory; use a path inside it",
            manifest_path.display()
        )
    };

    // A `..` above the deepest path that exists could climb anywhere. A
    // symlink that does not resolve cannot be shown to stay inside.
    let target = root.join(value);
    let mut existing = target.as_path();
    while existing.symlink_metadata().is_err() {
        match existing.parent() {
            Some(parent) if existing.components().next_back() != Some(Component::ParentDir) => {
                existing = parent;
            }
            _ => return Err(outside()),
        }
    }
    match std::fs::canonicalize(existing) {
        Ok(real) if real.starts_with(&root) => Ok(dir.join(value)),
        Ok(_) => Err(outside()),
        Err(e) => Err(format!(
            "project manifest '{}' uses {kind} '{value}', but '{}' cannot be resolved ({e}); fix or remove it",
            manifest_path.display(),
            existing.display()
        )),
    }
}

/// `path` with its directory resolved and its file name kept: a link at the
/// file name must not select the project it leads to.
#[cfg(feature = "loader-integrity-blake3")]
pub fn resolve_directory_of(path: &Path) -> std::io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
    let dir = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    Ok(std::fs::canonicalize(dir)?.join(name))
}

/// Find the nearest project above a directory, following its canonical identity.
pub fn find_project_manifest_from(start_dir: &Path) -> Option<PathBuf> {
    let start_dir = if start_dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        start_dir
    };
    let canonical = std::fs::canonicalize(start_dir).ok()?;
    let mut dir = Some(canonical.as_path());
    while let Some(current) = dir {
        let candidate = current.join("hiko.toml");
        if candidate.is_file() {
            return Some(candidate);
        }
        dir = current.parent();
    }
    None
}

#[cfg(feature = "loader-integrity-blake3")]
fn find_project_manifest_path(entry_file: &Path) -> Option<PathBuf> {
    entry_file.parent().and_then(find_project_manifest_from)
}

#[cfg(feature = "loader-integrity-blake3")]
fn load_import_loader_config(
    entry_file: &Path,
    needed_package: Option<&str>,
) -> Result<ImportLoaderConfig, CompileError> {
    let manifest_path = find_project_manifest_path(entry_file).ok_or_else(|| {
        CompileError::codegen(format!(
            "named imports require a project hiko.toml above '{}'",
            entry_file.display()
        ))
    })?;
    let manifest_text = std::fs::read_to_string(&manifest_path).map_err(|e| {
        CompileError::codegen(format!(
            "cannot read project manifest '{}': {e}",
            manifest_path.display()
        ))
    })?;
    let manifest: ImportProjectManifest = toml::from_str(&manifest_text).map_err(|e| {
        CompileError::codegen(format!(
            "invalid project manifest '{}': {}",
            manifest_path.display(),
            toml_error_text(&e, &manifest_text)
        ))
    })?;
    let lockfile_path =
        bounded_lockfile_path(&manifest_path, manifest.defaults.lockfile.as_deref())
            .map_err(CompileError::codegen)?;
    if !lockfile_path.is_file() {
        return Err(CompileError::codegen(format!(
            "project manifest '{}' references missing module lockfile '{}'{}",
            manifest_path.display(),
            lockfile_path.display(),
            loader_error_fix(needed_package)
        )));
    }
    Ok(ImportLoaderConfig {
        manifest_path,
        lockfile_path,
        manifest,
    })
}

#[cfg(feature = "loader-integrity-blake3")]
fn default_module_cache_dir() -> Result<PathBuf, CompileError> {
    if let Ok(home) = std::env::var("HOME") {
        return Ok(PathBuf::from(home).join(".hiko").join("lib-cache"));
    }
    Err(CompileError::codegen(
        "cannot determine module cache directory; HOME is not set",
    ))
}

/// The module cache of the project whose manifest is `manifest_path`: its
/// `[defaults] lib_cache`, relative to the manifest, else
/// `$HOME/.hiko/lib-cache`. An embedder's `ModuleLoaderOptions::cache_dir`
/// overrides both; `hiko install` has none.
#[cfg(feature = "loader-integrity-blake3")]
pub fn project_module_cache_dir(
    manifest_path: &Path,
    lib_cache: Option<&str>,
) -> Result<PathBuf, CompileError> {
    match lib_cache {
        Some(dir) => Ok(manifest_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(dir)),
        None => default_module_cache_dir(),
    }
}

/// The cache file for the module at `module_url` with BLAKE3 `hash` (hex,
/// without the `blake3:` prefix).
#[cfg(feature = "loader-integrity-blake3")]
pub fn module_cache_path(cache_dir: &Path, module_url: &str, hash: &str) -> PathBuf {
    let url_hash = blake3_hex(module_url.as_bytes());
    cache_dir.join(format!("{url_hash}-{hash}.hml"))
}

/// Store `source`, already checked against `hash`, as the cached copy of
/// the module at `module_url`.
#[cfg(feature = "loader-integrity-blake3")]
pub fn store_cached_module(
    cache_dir: &Path,
    module_url: &str,
    hash: &str,
    source: &str,
) -> Result<PathBuf, CompileError> {
    std::fs::create_dir_all(cache_dir).map_err(|e| {
        CompileError::codegen(format!(
            "cannot create module cache '{}': {e}",
            cache_dir.display()
        ))
    })?;
    let cache_path = module_cache_path(cache_dir, module_url, hash);
    write_verified_cache_file(&cache_path, source.as_bytes())?;
    Ok(cache_path)
}

#[cfg(any(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
pub(crate) fn verify_blake3(
    bytes: &[u8],
    expected_hash: &str,
    label: &str,
) -> Result<(), CompileError> {
    let actual = blake3_hex(bytes);
    if actual == expected_hash {
        Ok(())
    } else {
        Err(CompileError::codegen(format!(
            "{label} failed BLAKE3 verification: expected {expected_hash}, got {actual}"
        )))
    }
}

#[cfg(feature = "loader-integrity-blake3")]
fn write_verified_cache_file(cache_path: &Path, bytes: &[u8]) -> Result<(), CompileError> {
    let file_name = cache_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("module-cache.hml");
    let tmp_path = cache_path.with_file_name(format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&tmp_path, bytes).map_err(|e| {
        CompileError::codegen(format!(
            "cannot write cached module '{}': {e}",
            tmp_path.display()
        ))
    })?;
    if let Err(err) = std::fs::rename(&tmp_path, cache_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(CompileError::codegen(format!(
            "cannot write cached module '{}': {err}",
            cache_path.display()
        )));
    }
    Ok(())
}

#[cfg(feature = "loader-integrity-blake3")]
fn read_lockfile(lockfile_path: &Path) -> Result<ImportLockfile, CompileError> {
    let lockfile_text = std::fs::read_to_string(lockfile_path).map_err(|e| {
        CompileError::codegen(format!(
            "cannot read module lockfile '{}': {e}",
            lockfile_path.display()
        ))
    })?;
    let lockfile: ImportLockfile = toml::from_str(&lockfile_text).map_err(|e| {
        CompileError::codegen(format!(
            "invalid module lockfile '{}': {}",
            lockfile_path.display(),
            toml_error_text(&e, &lockfile_text)
        ))
    })?;
    validate_lockfile(&lockfile, lockfile_path)?;
    Ok(lockfile)
}

/// Read one package's metadata for a host bundle. This validates the lock,
/// not the bytes: resolve and read each source through the package catalog.
#[cfg(feature = "loader-integrity-blake3")]
pub fn locked_package(path: &Path, name: &str) -> Result<LockedPackage, CompileError> {
    read_lockfile(path)?.packages.remove(name).ok_or_else(|| {
        CompileError::codegen(format!("missing package '{name}' in '{}'", path.display()))
    })
}

#[cfg(feature = "loader-integrity-blake3")]
fn validate_lockfile(lockfile: &ImportLockfile, path: &Path) -> Result<(), CompileError> {
    if lockfile.schema_version != 1 {
        return Err(CompileError::codegen(format!(
            "unsupported module lockfile schema_version {} in '{}'; expected 1",
            lockfile.schema_version,
            path.display()
        )));
    }
    for (package_name, package) in &lockfile.packages {
        validate_package_name(
            package_name,
            &format!("package entry in '{}'", path.display()),
        )?;
        if package.version.trim().is_empty() {
            return Err(CompileError::codegen(format!(
                "package '{package_name}' in '{}' is missing version",
                path.display()
            )));
        }
        if package.base_url.trim().is_empty() {
            return Err(CompileError::codegen(format!(
                "package '{package_name}' in '{}' is missing base_url",
                path.display()
            )));
        }
        validate_remote_base_url(package_name, &package.base_url, path)?;
        for dependency in &package.dependencies {
            crate::package::validate_package_name(dependency)?;
        }
        for (module_name, hash) in &package.modules {
            if module_name.trim().is_empty() {
                return Err(CompileError::codegen(format!(
                    "package '{package_name}' in '{}' contains an empty module name",
                    path.display()
                )));
            }
            if module_name.split('.').any(str::is_empty) {
                return Err(CompileError::codegen(format!(
                    "module '{package_name}.{module_name}' in '{}' must use identifiers separated by dots",
                    path.display()
                )));
            }
            crate::package::module_file(module_name)?;
            if hash.trim().is_empty() {
                return Err(CompileError::codegen(format!(
                    "module '{package_name}.{module_name}' in '{}' is missing a BLAKE3 hash",
                    path.display()
                )));
            }
        }
    }
    Ok(())
}

#[cfg(feature = "loader-integrity-blake3")]
fn validate_lockfile_against_manifest(
    lockfile: &ImportLockfile,
    lockfile_path: &Path,
    config: &ImportLoaderConfig,
    needed_package: Option<&str>,
) -> Result<(), CompileError> {
    let needed = |package: &str| needed_package.filter(|p| *p == package);
    let fix = |package: &str| loader_error_fix(needed(package));
    let rewrite_fix = |package: &str| {
        needed(package)
            .map(|_| format!("; {INSTALL_REWRITES_LOCKFILE}"))
            .unwrap_or_default()
    };
    let dependencies = &config.manifest.dependencies;
    if dependencies.is_empty() {
        return Ok(());
    }

    for package_name in lockfile.packages.keys() {
        if !dependencies.contains_key(package_name) {
            return Err(CompileError::codegen(format!(
                "package '{package_name}' in '{}' is not declared in project manifest '{}'{}",
                lockfile_path.display(),
                config.manifest_path.display(),
                fix(package_name)
            )));
        }
    }

    for (package_name, dependency) in dependencies {
        let package = lockfile.packages.get(package_name).ok_or_else(|| {
            CompileError::codegen(format!(
                "dependency '{package_name}' declared in project manifest '{}' is missing from module lockfile '{}'{}",
                config.manifest_path.display(),
                lockfile_path.display(),
                fix(package_name)
            ))
        })?;
        if package.version != dependency.version {
            return Err(CompileError::codegen(format!(
                "dependency '{package_name}' version mismatch: project manifest '{}' requires {}, but module lockfile '{}' resolves {}{}",
                config.manifest_path.display(),
                dependency.version,
                lockfile_path.display(),
                package.version,
                rewrite_fix(package_name)
            )));
        }
        let registry = config
            .manifest
            .registries
            .get(&dependency.registry)
            .ok_or_else(|| {
                CompileError::codegen(format!(
                    "dependency '{package_name}' references unknown registry '{}' in project manifest '{}'{}",
                    dependency.registry,
                    config.manifest_path.display(),
                    needed(package_name)
                        .map(|_| format!(
                            "; add [registries.{}] to hiko.toml (see docs/language/imports.md), then run 'hiko install'",
                            dependency.registry
                        ))
                        .unwrap_or_default()
                ))
            })?;
        let expected_base_url = format!(
            "{}/{}-v{}",
            registry.url.trim_end_matches('/'),
            package_name,
            dependency.version
        );
        if package.base_url.trim_end_matches('/') != expected_base_url {
            return Err(CompileError::codegen(format!(
                "dependency '{package_name}' source mismatch: project manifest '{}' expects '{}', but module lockfile '{}' resolves '{}'{}",
                config.manifest_path.display(),
                expected_base_url,
                lockfile_path.display(),
                package.base_url,
                rewrite_fix(package_name)
            )));
        }
    }

    Ok(())
}

#[cfg(feature = "loader-integrity-blake3")]
fn validate_remote_base_url(
    package_name: &str,
    base_url: &str,
    path: &Path,
) -> Result<(), CompileError> {
    let base_url = base_url.trim();
    if base_url.starts_with("https://") {
        return Ok(());
    }
    if let Some(rest) = base_url.strip_prefix("http://") {
        // The authority ends at the first '/', '?' or '#'. '\' is treated as a
        // terminator too, since some URL parsers read it as a path separator.
        let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
        let host = authority
            .rsplit_once('@')
            .map(|(_, host)| host)
            .unwrap_or(authority);
        let host = host
            .strip_prefix('[')
            .and_then(|host| host.split_once(']').map(|(host, _)| host))
            .unwrap_or_else(|| host.split(':').next().unwrap_or(host));
        if matches!(host, "localhost" | "127.0.0.1" | "::1") {
            return Ok(());
        }
    }
    Err(CompileError::codegen(format!(
        "package '{package_name}' in '{}' uses insecure base_url '{base_url}'; use https:// or local http://127.0.0.1/localhost for development",
        path.display()
    )))
}

fn validate_package_name(package_name: &str, context: &str) -> Result<(), CompileError> {
    if package_name.trim().is_empty() {
        return Err(CompileError::codegen(format!(
            "{context} has an empty package name"
        )));
    }
    if package_name.starts_with("__") {
        return Err(CompileError::codegen(format!(
            "{context} uses reserved package name '{package_name}'; names starting with '__' are reserved"
        )));
    }
    crate::package::validate_package_name(package_name)
}

/// Split `Package.Module` or `Package.Nested.Module` into the package name
/// and the dotted module path, with segments validated as identifiers by
/// [`crate::package::import_path`]. `__Builtin` modules stay single-leaf.
fn split_import_name(module_name: &str) -> Result<(&str, &str), CompileError> {
    let (package, module) = crate::package::import_path(module_name)?;
    if is_internal_builtin_package(package) {
        if module.contains('.') {
            return Err(CompileError::codegen(format!(
                "named import '{module_name}' cannot nest; compiler-owned modules are single names"
            )));
        }
    } else if package != "Proj" {
        validate_package_name(package, &format!("named import '{module_name}'"))?;
    }
    Ok((package, module))
}

pub(crate) fn checked_builtin_module(
    import: &str,
    module: &str,
    owner: Option<&PackageOwner>,
    importer: &str,
    allow_ownerless: bool,
) -> Result<&'static InternalBuiltinModule, CompileError> {
    let module = internal_builtin_module(module).ok_or_else(|| {
        CompileError::codegen(format!("unknown internal builtin module '{import}'"))
    })?;
    // The Option ABI supplies the same locked Std identity as layout checks.
    let std = hiko_builtin_meta::OPTION_DATATYPE.package();
    let admitted = match owner {
        None => allow_ownerless,
        Some(owner) => {
            owner.is_builtin()
                || owner
                    .locked_identity()
                    .is_some_and(|(name, _, _)| name == std || name == module.package())
        }
    };
    if !admitted {
        let mut paths = Vec::new();
        for path in module.replacement_modules() {
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
        let mut message = format!(
            "`{importer}` cannot import `{import}`: only Std, or Hash and Http for their own module, may; import `{}`",
            paths.join("`, `")
        );
        let package = module.package();
        if package != std {
            message.push_str(&format!(
                " and declare the `{package}` dependency in hiko.toml"
            ));
        }
        return Err(CompileError::Type(TypeError {
            span: Span::dummy(),
            message,
        }));
    }
    if !module.enabled {
        return Err(CompileError::codegen(format!(
            "internal builtin module '{import}' is not available in this build of hiko; enable cargo feature '{}'",
            module.feature_name
        )));
    }
    Ok(module)
}

pub(crate) fn normalize_blake3(hash: &str) -> String {
    hash.trim()
        .strip_prefix("blake3:")
        .unwrap_or(hash.trim())
        .to_ascii_lowercase()
}

#[cfg(feature = "loader-embedded")]
fn resolve_embedded_module(
    embedded: &'static EmbeddedSources,
    module_name: &str,
    extension: Option<(ExtensionRequires, &'static str)>,
) -> Result<ResolvedImport, CompileError> {
    let module = embedded
        .modules
        .iter()
        .find(|m| m.import_name == module_name)
        .ok_or_else(|| {
            CompileError::codegen(format!(
                "named import '{module_name}' is not embedded in this artifact"
            ))
        })?;
    verify_blake3(
        module.source.as_bytes(),
        &normalize_blake3(module.blake3),
        &format!("embedded module '{module_name}'"),
    )
    .map_err(|e| {
        in_extension_module(
            extension,
            module_name,
            "the artifact's source differs from its pin, so rebuild it with build-vm --lock",
            e,
        )
    })?;
    Ok(ResolvedImport::Embedded {
        key: ImportSourceKey::Synthetic(module.import_name),
        owner: PackageOwner::locked(
            split_import_name(module.import_name)?.0,
            module.version,
            module.base_url,
        ),
        display_name: module_name.to_string(),
        source: module.source,
        base_dir: PathBuf::new(),
        module: true,
    })
}

#[cfg(not(feature = "loader-embedded"))]
fn resolve_embedded_module(
    _embedded: &'static EmbeddedSources,
    module_name: &str,
    _extension: Option<(ExtensionRequires, &'static str)>,
) -> Result<ResolvedImport, CompileError> {
    Err(CompileError::codegen(format!(
        "named import '{module_name}' needs embedded sources; enable cargo feature 'loader-embedded'"
    )))
}

struct Local {
    name: String,
    depth: u32,
    /// Set when a variable reference resolves to this local, either directly
    /// or as an upvalue of a nested function.
    used: Cell<bool>,
    /// A handler clause's continuation variable. It is not a value: its
    /// only use is `resume k e` at the end of a provider clause.
    continuation: bool,
}

struct UpvalueDesc {
    is_local: bool,
    index: u16,
}

/// A compiled function prototype whose closure has not been emitted yet.
struct PendingClosure {
    proto_idx: u16,
    n_captures: u8,
    upvalues: Vec<UpvalueDesc>,
}

struct FuncCtx {
    chunk: Chunk,
    locals: Vec<Local>,
    max_locals: usize,
    upvalues: Vec<UpvalueDesc>,
    scope_depth: u32,
    arity: u8,
    name: Option<String>,
    /// Constant pool indexes already used by this chunk, so repeated
    /// literals and global names share one entry.
    string_constants: HashMap<String, u16>,
    scalar_constants: HashMap<ScalarConstant, u16>,
    /// Slot of the continuation variable when this function is a provider
    /// clause; `resume k e` in its tail position returns `e`.
    provider_cont_slot: Option<u16>,
    /// Proto index reserved for this function before its body was compiled,
    /// so calls inside the body can be direct.
    reserved_proto: Option<u16>,
    /// This is the outermost function of a local recursive binding, so a
    /// call of its own name in its body is `CallSelf`.
    self_callable: bool,
}

impl FuncCtx {
    fn new(name: Option<String>, arity: u8) -> Self {
        FuncCtx {
            chunk: Chunk::default(),
            locals: Vec::new(),
            max_locals: 0,
            upvalues: Vec::new(),
            scope_depth: 0,
            arity,
            name,
            string_constants: HashMap::new(),
            scalar_constants: HashMap::new(),
            provider_cont_slot: None,
            reserved_proto: None,
            self_callable: false,
        }
    }
}

/// A top-level function with an entry that takes its arguments separately:
/// `flat` has `width` parameters and `wrapper` is the ordinary entry.
#[derive(Debug, Clone, Copy)]
struct FlatEntry {
    wrapper: u16,
    flat: u16,
    width: usize,
    shape: FlatShape,
}

/// How a call supplies the arguments of a [`FlatEntry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlatShape {
    /// `f (a, b)`: `wrapper` takes the tuple and calls `flat`.
    Tuple,
    /// `f a b`: `wrapper` is the usual chain of one-argument closures and
    /// `flat` compiles the same body, for calls that supply every argument.
    Curried,
}

/// Hashable identity of a non-string constant. Floats compare by bit
/// pattern, so `0.0` and `-0.0` stay distinct.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ScalarConstant {
    Int(i64),
    Float(u64),
    Word(u64),
    Char(char),
}

#[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
#[derive(Debug, Clone)]
struct ImportLoaderConfig {
    manifest_path: PathBuf,
    lockfile_path: PathBuf,
    manifest: ImportProjectManifest,
}

#[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportManifestDefaults {
    lockfile: Option<String>,
    /// Module cache directory, relative to the manifest's directory.
    lib_cache: Option<String>,
    #[serde(default)]
    #[serde(rename = "policy")]
    _policy: Option<String>,
}

#[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportRegistry {
    url: String,
}

#[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportDependency {
    version: String,
    registry: String,
}

#[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportProjectManifest {
    #[serde(default)]
    #[serde(rename = "project")]
    _project: toml::Table,
    #[serde(default)]
    defaults: ImportManifestDefaults,
    #[serde(default)]
    registries: HashMap<String, ImportRegistry>,
    #[serde(default)]
    dependencies: HashMap<String, ImportDependency>,
    #[serde(default)]
    #[serde(rename = "policies")]
    _policies: toml::Table,
}

#[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportLockfile {
    schema_version: u32,
    #[serde(default)]
    packages: HashMap<String, LockedPackage>,
}

#[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockedPackage {
    // One lockfile and immutable host catalog per compilation. Cache only the
    // package comparison, never local override selection or byte verification.
    #[cfg(feature = "loader-integrity-blake3")]
    #[serde(skip)]
    bundled: std::sync::OnceLock<bool>,
    pub version: String,
    pub base_url: String,
    // Deliberately required: old metadata must fail closed.
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub modules: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum ImportSourceKey {
    File(PathBuf),
    #[cfg(feature = "loader-integrity-blake3")]
    VerifiedFile(PathBuf),
    #[cfg(feature = "loader-integrity-blake3")]
    Bundled(String),
    #[cfg(feature = "loader-embedded")]
    Project(&'static str),
    Synthetic(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ImportKey {
    owner: Option<PackageOwner>,
    source: ImportSourceKey,
}

fn entry_package_owner(entry: Option<&Path>, embedded: bool) -> Option<PackageOwner> {
    if embedded {
        return Some(PackageOwner::embedded_project());
    }
    entry
        .and_then(Path::parent)
        .and_then(find_project_manifest_from)
        .and_then(|manifest| {
            manifest
                .parent()
                .map(|root| PackageOwner::project_root(root.into()))
        })
}

#[derive(Debug)]
enum ResolvedImport {
    File {
        canonical: PathBuf,
        display_name: String,
        owner: Option<PackageOwner>,
    },
    #[cfg(feature = "loader-integrity-blake3")]
    Verified {
        path: Option<PathBuf>,
        display_name: String,
        source: String,
        owner: PackageOwner,
    },
    Synthetic {
        import_name: &'static str,
        display_name: String,
        source: &'static str,
        base_dir: PathBuf,
        /// Set only by the embedded builtin resolver, never by extensions.
        builtin_module: Option<&'static InternalBuiltinModule>,
        owner: PackageOwner,
    },
    #[cfg(feature = "loader-embedded")]
    /// A source compiled into a sealed artifact (`EmbeddedSources`).
    Embedded {
        key: ImportSourceKey,
        owner: PackageOwner,
        display_name: String,
        source: &'static str,
        base_dir: PathBuf,
        /// A locked module: like a remote module, it may not `use` files.
        module: bool,
    },
}

impl ResolvedImport {
    fn key(&self) -> ImportKey {
        let source = match self {
            Self::File { canonical, .. } => ImportSourceKey::File(canonical.clone()),
            #[cfg(feature = "loader-integrity-blake3")]
            Self::Verified {
                path, display_name, ..
            } => match path {
                Some(path) => ImportSourceKey::VerifiedFile(path.clone()),
                None => ImportSourceKey::Bundled(display_name.clone()),
            },
            Self::Synthetic { import_name, .. } => ImportSourceKey::Synthetic(import_name),
            #[cfg(feature = "loader-embedded")]
            Self::Embedded { key, .. } => key.clone(),
        };
        ImportKey {
            owner: self.owner().cloned(),
            source,
        }
    }

    fn owner(&self) -> Option<&PackageOwner> {
        match self {
            Self::File { owner, .. } => owner.as_ref(),
            #[cfg(feature = "loader-integrity-blake3")]
            Self::Verified { owner, .. } => Some(owner),
            Self::Synthetic { owner, .. } => Some(owner),
            #[cfg(feature = "loader-embedded")]
            Self::Embedded { owner, .. } => Some(owner),
        }
    }

    /// Whether the source is checked against a module pin, including embedded sources.
    fn is_remote(&self) -> bool {
        match self {
            #[cfg(feature = "loader-integrity-blake3")]
            Self::Verified { .. } => true,
            #[cfg(feature = "loader-embedded")]
            Self::Embedded { module, .. } => *module,
            _ => false,
        }
    }

    fn display_name(&self) -> &str {
        match self {
            Self::File { display_name, .. } => display_name,
            #[cfg(feature = "loader-integrity-blake3")]
            Self::Verified { display_name, .. } => display_name,
            Self::Synthetic { display_name, .. } => display_name,
            #[cfg(feature = "loader-embedded")]
            Self::Embedded { display_name, .. } => display_name,
        }
    }

    fn load_source(&self) -> Result<(Cow<'_, str>, PathBuf), CompileError> {
        match self {
            Self::File { canonical, .. } => {
                let source = std::fs::read_to_string(canonical).map_err(|e| {
                    CompileError::codegen(format!("cannot read '{}': {e}", canonical.display()))
                })?;
                let base_dir = canonical.parent().unwrap_or(Path::new(".")).to_path_buf();
                Ok((Cow::Owned(source), base_dir))
            }
            #[cfg(feature = "loader-integrity-blake3")]
            Self::Verified { path, source, .. } => {
                let base_dir = path
                    .as_deref()
                    .map(|p| p.parent().unwrap_or(Path::new(".")).to_path_buf())
                    .unwrap_or_default();
                Ok((Cow::Borrowed(source.as_str()), base_dir))
            }
            Self::Synthetic {
                source, base_dir, ..
            } => Ok((Cow::Borrowed(*source), base_dir.clone())),
            #[cfg(feature = "loader-embedded")]
            Self::Embedded {
                source, base_dir, ..
            } => Ok((Cow::Borrowed(*source), base_dir.clone())),
        }
    }
}

#[derive(Debug)]
struct CachedImportedProgram {
    source_label: String,
    base_dir: PathBuf,
    decls: Vec<Decl>,
    builtin_module: Option<&'static InternalBuiltinModule>,
    /// Imported lexers currently reuse file_id 0, so spans alone are not
    /// compilation-wide expression identities.
    codegen: CodegenFacts,
    source_id: u64,
    interface: Arc<SourceInterface>,
    codegen_interface: Option<Arc<CodegenInterface>>,
}

/// Lookup aliases only. Slot/proto/tag arenas and pinned roots stay shared.
#[derive(Default)]
struct CodegenNames {
    source_id: Option<u64>,
    bindings: HashMap<String, String>,
    versions: HashMap<String, usize>,
    protos: HashMap<String, u16>,
    flat_protos: HashMap<String, FlatEntry>,
    constructors: HashMap<String, u16>,
    arities: HashMap<String, u8>,
    effects: HashMap<String, u16>,
    effect_declarations: HashMap<Span, u16>,
}

#[derive(Debug, Default)]
struct CodegenInterface {
    bindings: HashMap<String, String>,
    protos: HashMap<String, u16>,
    flat_protos: HashMap<String, FlatEntry>,
    constructors: HashMap<String, u16>,
    arities: HashMap<String, u8>,
    effects: HashMap<String, u16>,
}

#[cfg(feature = "loader-embedded")]
enum ScriptProject {
    Discover(HashMap<PathBuf, ProjectSource>),
    Replay(HashMap<&'static str, &'static str>),
}

pub struct Compiler {
    #[cfg(feature = "loader-embedded")]
    script_project: Option<ScriptProject>,
    functions: Vec<FunctionProto>,
    func_stack: Vec<FuncCtx>,
    constructor_tags: HashMap<String, u16>,
    constructor_arities: HashMap<String, u8>,
    /// Effect name -> tag for effect handler dispatch.
    effect_tags: HashMap<String, u16>,
    effect_declarations: HashMap<Span, u16>,
    next_effect_tag: usize,
    effect_metadata: Vec<crate::chunk::EffectMeta>,
    /// Public host lookup is distinct from the complete translation tag arena.
    entry_effect_tags: HashMap<String, u16>,
    next_source_id: u64,
    codegen_source_id: Option<u64>,
    /// Base directory for resolving relative local file includes via `use`.
    base_dir: PathBuf,
    /// Provenance of the source being inferred or compiled, including cached ASTs.
    source_owner: Option<PackageOwner>,
    source_label: Option<String>,
    allow_ownerless_builtins: bool,
    /// Builtin names, interned once for builtin-module desugaring. The
    /// interner is shared across imports, so the set never invalidates.
    reserved_builtin_names: Option<std::collections::HashSet<Symbol>>,
    /// Entry file for file-based compilation. External named-import loader state is derived lazily from this.
    #[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
    entry_file: Option<PathBuf>,
    /// Imports currently being loaded (for cycle detection).
    loading_imports: HashSet<ImportKey>,
    /// The extension module being inferred, if any: its library imports are
    /// checked against its extension's `requires`.
    importing_extension: Option<(ExtensionRequires, &'static str)>,
    /// Trusted source currently being compiled; its private names bypass user bindings.
    compiling_builtin: Option<&'static InternalBuiltinModule>,
    /// Successful inference records, retained through codegen. A codegen
    /// interface is installed only after that source compiled successfully.
    imported_programs: HashMap<ImportKey, CachedImportedProgram>,
    /// Named module lockfile loaded lazily from the entry program's project root.
    #[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
    import_lockfile: Option<ImportLockfile>,
    /// Where `import_lockfile` was read from.
    #[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
    import_lockfile_path: Option<PathBuf>,
    /// Cache directory for installed remote modules.
    #[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
    module_cache_dir: Option<PathBuf>,
    /// Caller-supplied overrides for named-import resolution.
    #[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
    loader_options: ModuleLoaderOptions,
    /// Global name -> proto_idx of the capture-free function it is currently
    /// bound to, for `CallDirect`. Every global rebinding clears the entry.
    global_protos: HashMap<String, u16>,
    /// Proto index the next `push_new_function` compiles into (see
    /// `reserve_proto`).
    pending_reserved_proto: Option<u16>,
    /// The next `push_new_function` starts a local recursive binding's
    /// function (see `FuncCtx::self_callable`).
    pending_self_callable: bool,
    /// Global name -> flat entry of a top-level function that takes one
    /// tuple (see `flat_tuple_width`). Valid only while `global_protos` still
    /// maps the name to the entry's wrapper.
    global_flat_protos: HashMap<String, FlatEntry>,
    /// Source name -> VM global name of the top-level binding in scope. A
    /// binding that shadows an earlier one, or a builtin, gets a fresh name
    /// (`x$1`, `x$2`, ...), so code compiled earlier keeps its binding.
    /// `$` cannot appear in a source identifier.
    global_bindings: HashMap<String, String>,
    /// Next identity suffix per source name; never reused after shadowing.
    global_versions: HashMap<String, usize>,
    /// Slots read by function/closure code that can run after a later rebind.
    pinned_global_slots: HashSet<u16>,
    /// VM global name -> slot, and the names in slot order.
    global_slots: HashMap<String, u16>,
    global_names: Vec<Arc<str>>,
    /// Shared type inference context (imports add to the same environment).
    infer_ctx: InferCtx,
    /// String interner for resolving symbols from the AST.
    interner: StringInterner,
}

impl Compiler {
    /// Compile a program from a file. Type inference is run first.
    /// `file_path` is used to resolve relative `use` imports.
    pub fn compile_file(
        program: Program,
        file_path: &Path,
    ) -> Result<(CompiledProgram, Vec<hiko_types::infer::Warning>), CompileError> {
        Self::compile_file_with_options(program, file_path, ModuleLoaderOptions::default())
    }

    /// Like [`Compiler::compile_file`], with overrides for how named imports
    /// listed in `hiko.lock.toml` are resolved. Every module is still
    /// verified against its lockfile BLAKE3 hash.
    pub fn compile_file_with_options(
        program: Program,
        file_path: &Path,
        loader_options: ModuleLoaderOptions,
    ) -> Result<(CompiledProgram, Vec<hiko_types::infer::Warning>), CompileError> {
        let base_dir = file_path.parent().unwrap_or(Path::new(".")).to_path_buf();
        let canonical =
            std::fs::canonicalize(file_path).unwrap_or_else(|_| file_path.to_path_buf());
        Self::compile_with_ctx(program, base_dir, Some(canonical), loader_options, false)
    }

    /// The lockfile that named imports in the project of `entry_file` use:
    /// the one its `hiko.toml` names.
    #[cfg(all(
        feature = "loader-named-imports",
        feature = "loader-http",
        feature = "loader-integrity-blake3"
    ))]
    pub fn project_lockfile_path(entry_file: &Path) -> Result<PathBuf, CompileError> {
        Ok(load_import_loader_config(entry_file, None)?.lockfile_path)
    }

    /// Read every module locked by the project containing `entry_file` through
    /// the normal loader and verify each BLAKE3 hash. `build-vm` embeds the
    /// verified sources in import-name order.
    #[cfg(feature = "loader-integrity-blake3")]
    pub fn locked_module_sources(
        entry_file: &Path,
        loader_options: ModuleLoaderOptions,
    ) -> Result<Vec<LockedModuleSource>, CompileError> {
        let canonical = resolve_directory_of(entry_file).unwrap_or_else(|_| entry_file.into());
        let base_dir = canonical.parent().unwrap_or(Path::new(".")).to_path_buf();
        let mut c = Compiler::new(
            base_dir,
            Some(canonical),
            loader_options,
            StringInterner::default(),
        );
        let (lockfile, _) = c.ensure_import_loader("the lockfile", None)?;
        let mut names = Vec::new();
        for (package_name, package) in &lockfile.packages {
            for (module, hash) in &package.modules {
                names.push((format!("{package_name}.{module}"), hash.clone()));
            }
        }
        names.sort();
        let mut sources = Vec::new();
        for (import_name, blake3) in names {
            let (package_name, leaf_module) = split_import_name(&import_name)?;
            let ResolvedImport::Verified { source, owner, .. } =
                c.resolve_external_named_import(&import_name, package_name, leaf_module)?
            else {
                unreachable!("external named imports resolve to verified sources");
            };
            sources.push(LockedModuleSource {
                owner,
                dependencies: c.import_lockfile.as_ref().unwrap().packages[package_name]
                    .dependencies
                    .clone(),
                import_name,
                digest: normalize_blake3(&blake3),
                blake3,
                source,
            });
        }
        Ok(sources)
    }

    /// Follow only the script's local project imports on disk. All libraries
    /// must come from the supplied sealed inputs, even when the lock is empty.
    #[cfg(feature = "loader-embedded")]
    pub fn project_inventory(
        program: Program,
        script: &Path,
        options: ModuleLoaderOptions,
    ) -> Result<Vec<ProjectSource>, CompileError> {
        if options.embedded.is_none() {
            return Err(CompileError::codegen(
                "project discovery requires embedded libraries",
            ));
        }
        let entry = std::fs::canonicalize(script).map_err(|e| {
            CompileError::codegen(format!("cannot resolve script '{}': {e}", script.display()))
        })?;
        let owner = entry_package_owner(Some(&entry), false);
        let (mut compiler, decls) =
            Self::prepare_entry(program, PathBuf::new(), Some(entry), options);
        compiler.source_owner = owner;
        compiler.script_project = Some(ScriptProject::Discover(HashMap::new()));
        compiler.compile_entry(&decls)?;
        let Some(ScriptProject::Discover(records)) = compiler.script_project else {
            unreachable!("compilation does not change the project mode")
        };
        let mut sources: Vec<_> = records.into_values().collect();
        sources.sort_by(|a, b| a.import_name.cmp(&b.import_name));
        Ok(sources)
    }

    /// Compile a sealed script with its own immutable project namespace.
    #[cfg(feature = "loader-embedded")]
    pub fn compile_embedded_script(
        program: Program,
        options: ModuleLoaderOptions,
        project: &EmbeddedProject,
    ) -> Result<(CompiledProgram, Vec<hiko_types::infer::Warning>), CompileError> {
        if options.embedded.is_none() {
            return Err(CompileError::codegen(
                "sealed scripts require embedded libraries",
            ));
        }
        let mut sources = HashMap::new();
        for module in project.modules {
            let name = module.import_name;
            if !matches!(crate::package::import_path(name), Ok(("Proj", _))) {
                return Err(CompileError::codegen(format!(
                    "invalid embedded project name '{name}'; rebuild with build-vm --script"
                )));
            }
            if sources.insert(name, module.source).is_some() {
                return Err(CompileError::codegen(format!(
                    "duplicate embedded project module '{name}'; rebuild with build-vm --script"
                )));
            }
            verify_blake3(
                module.source.as_bytes(),
                module.blake3,
                &format!("embedded project module '{name}' (rebuild with build-vm --script)"),
            )?;
        }
        let (mut compiler, decls) = Self::prepare_entry(program, PathBuf::new(), None, options);
        compiler.script_project = Some(ScriptProject::Replay(sources));
        compiler.compile_entry(&decls)?;
        compiler.finish_entry()
    }

    /// Compile a sealed artifact's entry without consulting project source files.
    pub fn compile_embedded(
        program: Program,
        options: ModuleLoaderOptions,
    ) -> Result<(CompiledProgram, Vec<hiko_types::infer::Warning>), CompileError> {
        Self::compile_with_ctx(program, PathBuf::new(), None, options, false)
    }

    /// Compile a program without a file context (e.g., from a string).
    pub fn compile(
        program: Program,
    ) -> Result<(CompiledProgram, Vec<hiko_types::infer::Warning>), CompileError> {
        Self::compile_with_options(program, ModuleLoaderOptions::default())
    }

    /// Like [`Compiler::compile`], with loader options (and so extensions).
    pub fn compile_with_options(
        program: Program,
        loader_options: ModuleLoaderOptions,
    ) -> Result<(CompiledProgram, Vec<hiko_types::infer::Warning>), CompileError> {
        Self::compile_with_ctx(program, PathBuf::from("."), None, loader_options, false)
    }

    /// For Rust tools and tests of native interfaces. Only an ownerless entry
    /// may import internal modules; imported sources and runtime policy checks
    /// retain their normal restrictions.
    pub fn compile_with_internal_builtins(
        program: Program,
        loader_options: ModuleLoaderOptions,
    ) -> Result<(CompiledProgram, Vec<hiko_types::infer::Warning>), CompileError> {
        Self::compile_with_ctx(program, PathBuf::from("."), None, loader_options, true)
    }

    fn new(
        base_dir: PathBuf,
        entry_file: Option<PathBuf>,
        loader_options: ModuleLoaderOptions,
        interner: StringInterner,
    ) -> Compiler {
        let source_owner =
            entry_package_owner(entry_file.as_deref(), loader_options.embedded.is_some());
        let mut c = Compiler {
            #[cfg(feature = "loader-embedded")]
            script_project: None,
            functions: Vec::new(),
            reserved_builtin_names: None,
            func_stack: vec![FuncCtx::new(None, 0)],
            constructor_tags: HashMap::new(),
            constructor_arities: HashMap::new(),
            effect_tags: HashMap::new(),
            effect_declarations: HashMap::new(),
            next_effect_tag: 0,
            effect_metadata: Vec::new(),
            entry_effect_tags: HashMap::new(),
            next_source_id: 1,
            codegen_source_id: None,
            base_dir,
            source_owner,
            source_label: None,
            allow_ownerless_builtins: false,
            entry_file,
            loading_imports: HashSet::new(),
            importing_extension: None,
            compiling_builtin: None,
            imported_programs: HashMap::new(),
            import_lockfile: None,
            import_lockfile_path: None,
            module_cache_dir: None,
            loader_options,
            global_protos: HashMap::new(),
            pending_reserved_proto: None,
            pending_self_callable: false,
            global_flat_protos: HashMap::new(),
            global_bindings: HashMap::new(),
            global_versions: HashMap::new(),
            pinned_global_slots: HashSet::new(),
            global_slots: HashMap::new(),
            global_names: Vec::new(),
            infer_ctx: InferCtx::new(),
            interner,
        };
        c.infer_ctx.interner = c.interner.clone();
        c.infer_ctx
            .swap_source_names(&mut SourceNames::for_source(Some(0), None));
        c
    }

    fn compile_with_ctx(
        program: Program,
        base_dir: PathBuf,
        entry_file: Option<PathBuf>,
        loader_options: ModuleLoaderOptions,
        allow_ownerless_builtins: bool,
    ) -> Result<(CompiledProgram, Vec<hiko_types::infer::Warning>), CompileError> {
        let (mut c, decls) = Self::prepare_entry(program, base_dir, entry_file, loader_options);
        c.allow_ownerless_builtins = allow_ownerless_builtins;
        c.compile_entry(&decls)?;
        c.finish_entry()
    }

    fn prepare_entry(
        program: Program,
        base_dir: PathBuf,
        entry_file: Option<PathBuf>,
        loader_options: ModuleLoaderOptions,
    ) -> (Self, Vec<Decl>) {
        let program = hiko_syntax::desugar::desugar_program(program);
        let program = hiko_syntax::constfold::fold_program(program);
        (
            Self::new(base_dir, entry_file, loader_options, program.interner),
            program.decls,
        )
    }

    fn compile_entry(&mut self, desugared: &[Decl]) -> Result<(), CompileError> {
        if let Some(entry) = &self.entry_file {
            self.loading_imports.insert(ImportKey {
                owner: self.source_owner.clone(),
                source: ImportSourceKey::File(entry.clone()),
            });
        }
        self.validate_package_metadata()?;
        self.loader_options
            .extensions
            .bind_basis(&mut self.infer_ctx)
            .map_err(CompileError::Codegen)?;

        // Pass 1: type inference (all type errors reported before any codegen)
        for decl in desugared {
            self.infer_decl_pass(decl)?;
        }

        // Sync interner back after inference (imports may have added symbols)
        self.interner = self.infer_ctx.interner.clone();

        // Pass 2: codegen
        for decl in desugared {
            self.compile_decl(decl)?;
        }
        self.emit(Op::Halt);
        Ok(())
    }

    fn finish_entry(
        mut self,
    ) -> Result<(CompiledProgram, Vec<hiko_types::infer::Warning>), CompileError> {
        let main = self.func_stack.pop().unwrap();
        let warnings = self.infer_ctx.warnings;
        let visible_effect_tags: HashSet<_> = self.entry_effect_tags.values().copied().collect();
        let effects = self
            .entry_effect_tags
            .into_iter()
            .map(|(name, tag)| crate::chunk::EffectMeta { name, tag })
            .chain(
                self.effect_metadata
                    .into_iter()
                    .filter(|meta| !visible_effect_tags.contains(&meta.tag))
                    .map(|meta| crate::chunk::EffectMeta {
                        name: format!("$effect{}:{}", meta.tag, meta.name),
                        tag: meta.tag,
                    }),
            )
            .collect::<Vec<_>>();
        Ok((
            CompiledProgram {
                main: Arc::new(main.chunk),
                main_n_locals: checked_u16(main.max_locals, "local slots")?,
                functions: Arc::<[FunctionProto]>::from(self.functions),
                effects: Arc::from(effects),
                globals: Arc::from(self.global_names),
            },
            warnings,
        ))
    }

    // ── Utilities ────────────────────────────────────────────────────

    fn ctx(&self) -> &FuncCtx {
        self.func_stack.last().unwrap()
    }
    fn ctx_mut(&mut self) -> &mut FuncCtx {
        self.func_stack.last_mut().unwrap()
    }
    fn chunk(&mut self) -> &mut Chunk {
        &mut self.func_stack.last_mut().unwrap().chunk
    }
    fn emit(&mut self, op: Op) {
        self.chunk().emit_op(op);
    }
    fn emit_span(&mut self, span: hiko_syntax::span::Span) {
        self.chunk().record_span(span);
    }
    fn emit_u8(&mut self, val: u8) {
        self.chunk().emit_u8(val);
    }
    fn emit_u16(&mut self, val: u16) {
        self.chunk().emit_u16(val);
    }
    fn emit_constant(&mut self, c: Constant) -> Result<(), CompileError> {
        let idx = self.add_constant(c)?;
        self.emit(Op::Const);
        self.emit_u16(idx);
        Ok(())
    }
    fn emit_jump(&mut self, op: Op) -> usize {
        self.chunk().emit_jump(op)
    }
    fn patch_jump(&mut self, pos: usize) -> Result<(), CompileError> {
        self.chunk().patch_jump(pos).map_err(CompileError::codegen)
    }
    /// Add a constant to the current chunk, reusing an existing equal entry.
    fn add_constant(&mut self, c: Constant) -> Result<u16, CompileError> {
        let key = match &c {
            Constant::String(s) => return self.add_string_constant(s),
            Constant::Int(n) => ScalarConstant::Int(*n),
            Constant::Float(f) => ScalarConstant::Float(f.to_bits()),
            Constant::Word(w) => ScalarConstant::Word(*w),
            Constant::Char(c) => ScalarConstant::Char(*c),
        };
        if let Some(&idx) = self.ctx().scalar_constants.get(&key) {
            return Ok(idx);
        }
        let idx = self
            .chunk()
            .add_constant(c)
            .map_err(CompileError::codegen)?;
        self.ctx_mut().scalar_constants.insert(key, idx);
        Ok(idx)
    }

    fn add_string_constant(&mut self, s: &str) -> Result<u16, CompileError> {
        if let Some(&idx) = self.ctx().string_constants.get(s) {
            return Ok(idx);
        }
        let idx = self
            .chunk()
            .add_constant(Constant::String(s.to_string()))
            .map_err(CompileError::codegen)?;
        self.ctx_mut().string_constants.insert(s.to_string(), idx);
        Ok(idx)
    }

    fn push_new_function(&mut self, name: Option<String>) {
        let mut ctx = FuncCtx::new(name, 1);
        ctx.reserved_proto = self.pending_reserved_proto.take();
        ctx.self_callable = std::mem::take(&mut self.pending_self_callable);
        self.func_stack.push(ctx);
    }

    /// Reserve a proto index for a function whose body is not compiled yet,
    /// so calls to it can be compiled first. The next `push_new_function`
    /// compiles into it.
    fn reserve_proto(&mut self) -> Result<u16, CompileError> {
        let idx = checked_u16(self.functions.len(), "functions")?;
        self.functions.push(FunctionProto {
            name: None,
            arity: 0,
            n_captures: 0,
            n_locals: 0,
            chunk: Chunk::default(),
        });
        Ok(idx)
    }

    // ── Variable resolution ──────────────────────────────────────────

    fn resolve_local(&self, name: &str) -> Option<u16> {
        for (i, local) in self.ctx().locals.iter().enumerate().rev() {
            if local.name == name {
                local.used.set(true);
                return Some(i as u16);
            }
        }
        None
    }

    fn resolve_upvalue(&mut self, name: &str) -> Option<u16> {
        let depth = self.func_stack.len();
        self.resolve_upvalue_at(name, depth - 1)
    }

    fn resolve_upvalue_at(&mut self, name: &str, func_idx: usize) -> Option<u16> {
        if func_idx == 0 {
            return None;
        }
        for (i, local) in self.func_stack[func_idx - 1]
            .locals
            .iter()
            .enumerate()
            .rev()
        {
            if local.name == name {
                local.used.set(true);
                return Some(self.add_upvalue(func_idx, true, i as u16));
            }
        }
        if let Some(uv_idx) = self.resolve_upvalue_at(name, func_idx - 1) {
            return Some(self.add_upvalue(func_idx, false, uv_idx));
        }
        None
    }

    /// Whether `name` resolves to a handler clause's continuation variable,
    /// searching scopes in the same order as `resolve_local` and
    /// `resolve_upvalue`.
    fn is_continuation(&self, name: &str) -> bool {
        self.func_stack
            .iter()
            .rev()
            .find_map(|ctx| ctx.locals.iter().rev().find(|local| local.name == name))
            .is_some_and(|local| local.continuation)
    }

    fn add_continuation_local(&mut self, name: String) -> u16 {
        let slot = self.add_local(name);
        self.ctx_mut().locals[slot as usize].continuation = true;
        slot
    }

    fn add_upvalue(&mut self, func_idx: usize, is_local: bool, index: u16) -> u16 {
        let ctx = &mut self.func_stack[func_idx];
        for (i, uv) in ctx.upvalues.iter().enumerate() {
            if uv.is_local == is_local && uv.index == index {
                return i as u16;
            }
        }
        let idx = ctx.upvalues.len() as u16;
        ctx.upvalues.push(UpvalueDesc { is_local, index });
        idx
    }

    fn emit_get_local(&mut self, slot: u16) {
        match slot {
            0 => self.emit(Op::GetLocal0),
            1 => self.emit(Op::GetLocal1),
            2 => self.emit(Op::GetLocal2),
            3 => self.emit(Op::GetLocal3),
            _ => {
                self.emit(Op::GetLocal);
                self.emit_u16(slot);
            }
        }
    }

    fn emit_set_local(&mut self, slot: u16) {
        match slot {
            0 => self.emit(Op::SetLocal0),
            1 => self.emit(Op::SetLocal1),
            2 => self.emit(Op::SetLocal2),
            3 => self.emit(Op::SetLocal3),
            _ => {
                self.emit(Op::SetLocal);
                self.emit_u16(slot);
            }
        }
    }

    /// Push field `idx` of the tuple or data value in local `slot`: one
    /// `GetLocalField0`/`GetLocalField1` for the first two fields.
    fn emit_local_field(&mut self, slot: u16, idx: usize) -> Result<(), CompileError> {
        match idx {
            0 | 1 => {
                self.emit(if idx == 0 {
                    Op::GetLocalField0
                } else {
                    Op::GetLocalField1
                });
                self.emit_u16(slot);
                Ok(())
            }
            _ => {
                self.emit_get_local(slot);
                self.emit_get_field(idx)
            }
        }
    }

    fn emit_get_field(&mut self, idx: usize) -> Result<(), CompileError> {
        match idx {
            0 => self.emit(Op::GetField0),
            1 => self.emit(Op::GetField1),
            _ => {
                let idx = checked_u8(idx, "tuple fields")?;
                self.emit(Op::GetField);
                self.emit_u8(idx);
            }
        }
        Ok(())
    }

    fn emit_make_tuple(&mut self, len: usize) -> Result<(), CompileError> {
        let len = checked_u8(len, "tuple elements")?;
        self.emit(Op::MakeTuple);
        self.emit_u8(len);
        Ok(())
    }

    /// The local slot `expr` reads, if it is a plain local variable.
    fn local_var(&self, expr: &Expr) -> Option<u16> {
        let ExprKind::Var(sym) = &strip_parens(expr).kind else {
            return None;
        };
        self.local_slot(self.interner.resolve(*sym))
    }

    /// The local slot `name` reads; a private builtin name is never local.
    fn local_slot(&self, name: &str) -> Option<u16> {
        if self.is_private_builtin(name) {
            return None;
        }
        self.resolve_local(name)
    }

    fn emit_get_var(&mut self, name: &str) -> Result<(), CompileError> {
        if let Some(slot) = self.local_slot(name) {
            self.emit_get_local(slot);
            return Ok(());
        }
        if !self.is_private_builtin(name)
            && let Some(idx) = self.resolve_upvalue(name)
        {
            self.emit(Op::GetUpvalue);
            self.emit_u16(idx);
            return Ok(());
        }
        let slot = self.global_slot(name)?;
        if self.func_stack.len() > 1 {
            self.pinned_global_slots.insert(slot);
        }
        self.emit(Op::GetGlobal);
        self.emit_u16(slot);
        Ok(())
    }

    /// VM global name for the top-level binding of `name` in scope; a name
    /// with no top-level binding is a builtin.
    fn global_name<'a>(&'a self, name: &'a str) -> &'a str {
        if self.is_private_builtin(name) {
            return name;
        }
        self.global_bindings.get(name).map_or(name, String::as_str)
    }

    fn is_private_builtin(&self, name: &str) -> bool {
        self.compiling_builtin.is_some_and(|module| {
            hiko_builtin_meta::builtin_meta(name)
                .is_some_and(|meta| meta.surface.is_owned_by(module.import_name))
        })
    }

    /// Start a new top-level binding of `name`: later references resolve to
    /// it, earlier code keeps the binding it was compiled against.
    fn declare_global(&mut self, name: &str) {
        // An export shadows a private main-frame value of the same name.
        // Keep its slot intact for closures already capturing it.
        if self.func_stack.len() == 1 {
            for local in &mut self.ctx_mut().locals {
                if local.name == name {
                    local.name.clear();
                }
            }
        }
        let extensions = &self.loader_options.extensions;
        let next = self
            .global_versions
            .entry(name.to_string())
            .or_insert_with(|| {
                usize::from(
                    hiko_builtin_meta::builtin_meta(name).is_some() || extensions.has_builtin(name),
                )
            });
        let version = *next;
        *next += 1;
        let storage = match self.codegen_source_id {
            Some(id) => format!("$source{id}:{name}"),
            None => name.to_string(),
        };
        let global = if version > 0 {
            format!("{storage}${version}")
        } else {
            storage
        };
        if let Some(previous) = self
            .global_bindings
            .insert(name.to_string(), global.clone())
            && let Some(&slot) = self.global_slots.get(&previous)
            && !self.pinned_global_slots.contains(&slot)
        {
            // Main-chunk reads have consumed their values before this store.
            // Only deferred reads in functions/closures need historical roots.
            self.global_slots.remove(&previous);
            self.global_names[usize::from(slot)] = Arc::from(global.as_str());
            self.global_slots.insert(global, slot);
        }
    }

    fn emit_set_global(&mut self, name: &str) -> Result<(), CompileError> {
        self.declare_global(name);
        self.emit_set_declared_global(name)
    }

    /// Store into the binding of `name` that `declare_global` started.
    fn emit_set_declared_global(&mut self, name: &str) -> Result<(), CompileError> {
        // The global may no longer hold the function recorded for direct calls.
        self.global_protos.remove(name);
        let slot = self.global_slot(name)?;
        self.emit(Op::SetGlobal);
        self.emit_u16(slot);
        Ok(())
    }

    /// Slot of the global that `name` refers to here, assigned on first use.
    fn global_slot(&mut self, name: &str) -> Result<u16, CompileError> {
        if !self.global_bindings.contains_key(name) && !self.is_authorized_raw_builtin(name) {
            return Err(CompileError::codegen(format!(
                "unbound codegen binding '{name}'"
            )));
        }
        let global = self.global_name(name);
        if let Some(&slot) = self.global_slots.get(global) {
            return Ok(slot);
        }
        let slot = checked_u16(self.global_names.len(), "globals")?;
        let global = global.to_string();
        self.global_names.push(Arc::from(global.as_str()));
        self.global_slots.insert(global, slot);
        Ok(slot)
    }

    /// Proto index for a `CallDirect` to `name`: only when `name` resolves to
    /// a global that is currently bound to a capture-free function.
    fn direct_call_proto(&mut self, name: &str) -> Option<u16> {
        if self.is_private_builtin(name) {
            return None;
        }
        if self.resolve_local(name).is_some() || self.resolve_upvalue(name).is_some() {
            return None;
        }
        self.global_protos.get(name).copied()
    }

    /// Flat proto for a direct call of `name` with `width` arguments in
    /// `shape`, while `name` is still bound to that function.
    fn direct_flat_proto(&mut self, name: &str, width: usize, shape: FlatShape) -> Option<u16> {
        let entry = *self.global_flat_protos.get(name)?;
        (entry.shape == shape
            && entry.width == width
            && self.direct_call_proto(name) == Some(entry.wrapper))
        .then_some(entry.flat)
    }

    /// At top level, the proto and flat entry, if any, of the capture-free
    /// function `name` is bound to.
    fn global_function_entries(&mut self, name: &str) -> Option<(u16, Option<FlatEntry>)> {
        if self.ctx().scope_depth != 0 {
            return None;
        }
        let proto = self.direct_call_proto(name)?;
        let flat = self
            .global_flat_protos
            .get(name)
            .copied()
            .filter(|entry| entry.wrapper == proto);
        Some((proto, flat))
    }

    /// Let the global `name`, now bound to the same function, keep its
    /// direct and flat entries.
    fn alias_global_function(&mut self, name: String, (proto, flat): (u16, Option<FlatEntry>)) {
        if let Some(entry) = flat {
            self.global_flat_protos.insert(name.clone(), entry);
        }
        self.global_protos.insert(name, proto);
    }

    /// For a top-level `val x = f` where `f` is a capture-free global
    /// function: `x` and `f`'s entries.
    fn global_fun_alias(
        &mut self,
        pat: &Pat,
        expr: &Expr,
    ) -> Option<(String, (u16, Option<FlatEntry>))> {
        let PatKind::Var(alias) = &strip_pat_parens(pat).kind else {
            return None;
        };
        let ExprKind::Var(target) = &strip_parens(expr).kind else {
            return None;
        };
        let target = self.interner.resolve(*target).to_string();
        let entries = self.global_function_entries(&target)?;
        Some((self.interner.resolve(*alias).to_string(), entries))
    }

    fn forget_global_proto(&mut self, name: &str) {
        if self.ctx().scope_depth == 0 {
            self.global_protos.remove(name);
        }
    }

    /// After binding `name` to the closure of the function finished last,
    /// record it for direct calls when it is a capture-free global.
    fn register_global_proto(&mut self, name: &str) {
        if self.ctx().scope_depth != 0 {
            return;
        }
        let Some(proto) = self.functions.last() else {
            return;
        };
        if proto.n_captures == 0 {
            // finish_function already checked that the index fits in u16.
            let proto_idx = (self.functions.len() - 1) as u16;
            self.global_protos.insert(name.to_string(), proto_idx);
        }
    }

    /// Add a local in the current scope and return its slot. Slots above
    /// u16::MAX are rejected when the function is finished (max_locals).
    fn add_local(&mut self, name: String) -> u16 {
        let ctx = self.ctx_mut();
        let depth = ctx.scope_depth;
        ctx.locals.push(Local {
            name,
            depth,
            used: Cell::new(false),
            continuation: false,
        });
        ctx.max_locals = ctx.max_locals.max(ctx.locals.len());
        (ctx.locals.len() - 1) as u16
    }

    fn begin_scope(&mut self) {
        self.ctx_mut().scope_depth += 1;
    }

    fn end_scope_keep_result(&mut self) {
        let depth = self.ctx().scope_depth;
        let mut n = 0;
        while self.ctx().locals.last().is_some_and(|l| l.depth == depth) {
            self.ctx_mut().locals.pop();
            n += 1;
        }
        self.ctx_mut().scope_depth -= 1;
        if n > 0 {
            let base = self.ctx().locals.len();
            self.emit_set_local(base as u16);
            for _ in 0..n - 1 {
                self.emit(Op::Pop);
            }
        }
    }

    fn bind_name(&mut self, name: &str) -> Result<(), CompileError> {
        if self.ctx().scope_depth == 0 {
            self.emit_set_global(name)?;
        } else {
            self.add_local(name.to_string());
        }
        Ok(())
    }

    /// Emit GetLocal slot + GetField idx, add as temp local, return new slot.
    fn emit_field_extract(&mut self, slot: u16, idx: usize) -> Result<u16, CompileError> {
        self.emit_local_field(slot, idx)?;
        Ok(self.add_local("_tmp".to_string()))
    }

    /// Emit tag check: JumpIfLocalNotTag slot tag → fail.
    fn emit_tag_check(&mut self, slot: u16, tag: u16, fail_jumps: &mut Vec<(usize, usize)>) {
        let jmp = self.chunk().emit_local_tag_jump(slot, tag);
        fail_jumps.push((jmp, self.ctx().locals.len()));
    }

    /// Emit scalar comparison: GetLocal slot, push value, JumpIfNotEq → fail.
    fn emit_scalar_check(
        &mut self,
        slot: u16,
        value: Constant,
        fail_jumps: &mut Vec<(usize, usize)>,
    ) -> Result<(), CompileError> {
        self.emit_get_local(slot);
        self.emit_constant(value)?;
        let jmp = self.emit_jump(Op::JumpIfNotEq);
        fail_jumps.push((jmp, self.ctx().locals.len()));
        Ok(())
    }

    /// Compile `cond` and a jump taken when it is false. A comparison of two
    /// operands becomes one compare-and-branch instruction.
    fn compile_cond_jump(&mut self, cond: &Expr) -> Result<usize, CompileError> {
        let cond = strip_parens(cond);
        if let ExprKind::BinOp(op, lhs, rhs) = &cond.kind
            && !matches!(op, BinOp::Andalso | BinOp::Orelse | BinOp::Pipe)
        {
            let resolved = self
                .resolve_generic_binop(*op, cond.span)
                .unwrap_or_else(|| binop_to_op(*op));
            let jump = match resolved {
                Op::Eq => Some(Op::JumpIfNotEq),
                Op::Ne => Some(Op::JumpIfEq),
                Op::LtInt => Some(Op::JumpIfNotLtInt),
                Op::GtInt => Some(Op::JumpIfNotGtInt),
                Op::LeInt => Some(Op::JumpIfNotLeInt),
                Op::GeInt => Some(Op::JumpIfNotGeInt),
                _ => None,
            };
            if let Some(jump) = jump {
                self.compile_operands(&[lhs, rhs])?;
                return Ok(self.emit_jump(jump));
            }
        }
        self.compile_expr(cond)?;
        Ok(self.emit_jump(Op::JumpIfFalse))
    }

    // ── Declarations ─────────────────────────────────────────────────

    fn compile_decl(&mut self, decl: &Decl) -> Result<(), CompileError> {
        match &decl.kind {
            DeclKind::Val(pat, expr) => {
                let alias = self.global_fun_alias(pat, expr);
                self.compile_expr(expr)?;
                if let (PatKind::Constructor(alias, None), ExprKind::Constructor(target)) =
                    (&pat.kind, &expr.kind)
                {
                    let name = self.interner.resolve(*alias).to_string();
                    let target = self.interner.resolve(*target);
                    let tag = self.constructor_tags.get(target).copied().ok_or_else(|| {
                        CompileError::codegen(format!("missing constructor alias: {name}"))
                    })?;
                    let arity = self
                        .constructor_arities
                        .get(target)
                        .copied()
                        .ok_or_else(|| {
                            CompileError::codegen(format!("missing constructor arity: {target}"))
                        })?;
                    self.constructor_tags.insert(name.clone(), tag);
                    self.constructor_arities.insert(name.clone(), arity);
                    return self.bind_name(&name);
                }
                self.compile_binding_pattern(pat)?;
                // The global now holds the same capture-free function, so it
                // keeps that function's direct and flat entries.
                if let Some((name, entries)) = alias {
                    self.alias_global_function(name, entries);
                }
                Ok(())
            }
            DeclKind::ValRec(sym, expr) => {
                let name = self.interner.resolve(*sym).to_string();
                if self.ctx().scope_depth > 0
                    && let ExprKind::Fn(pat, body) = &expr.kind
                {
                    return self.compile_local_rec_group(vec![name.clone()], |c, _| {
                        c.compile_lambda_proto(Some(name.clone()), pat, body)
                    });
                }
                self.forget_global_proto(&name);
                if self.ctx().scope_depth > 0 {
                    self.compile_expr(expr)?;
                    return self.bind_name(&name);
                }
                // Recursive: the body refers to the new binding.
                self.declare_global(&name);
                self.compile_expr(expr)?;
                self.emit_set_declared_global(&name)
            }
            DeclKind::Fun(bindings) if self.ctx().scope_depth > 0 => {
                let names = bindings
                    .iter()
                    .map(|b| self.interner.resolve(b.name).to_string())
                    .collect();
                self.compile_local_rec_group(names, |c, i| c.compile_fun_binding(&bindings[i]))
            }
            DeclKind::Fun(bindings) => {
                // `fun` is recursive: inside the bodies, these names refer to
                // the new bindings, never to an earlier global function.
                // Only capture-free members can be direct-call targets. A
                // captured export uses the same environment as any closure.
                let mut private: HashSet<_> = self
                    .ctx()
                    .locals
                    .iter()
                    .map(|local| local.name.as_str())
                    .filter(|name| !name.is_empty() && !self.is_private_builtin(name))
                    .collect();
                for binding in bindings {
                    private.remove(self.interner.resolve(binding.name));
                }
                let captures = if private.is_empty() {
                    vec![false; bindings.len()]
                } else {
                    let mut analysis =
                        crate::captures::PrivateCaptures::new(private, &self.interner);
                    bindings
                        .iter()
                        .map(|binding| analysis.function(binding))
                        .collect()
                };
                let mut members = Vec::with_capacity(bindings.len());
                for (binding, &captures) in bindings.iter().zip(&captures) {
                    let name = self.interner.resolve(binding.name).to_string();
                    self.declare_global(&name);
                    let proto_idx = self.reserve_proto()?;
                    self.global_protos.remove(&name);
                    self.global_flat_protos.remove(&name);
                    if !captures {
                        self.global_protos.insert(name.clone(), proto_idx);
                    }
                    let flat = match flat_shape(binding).filter(|_| !captures) {
                        Some((width, shape)) => {
                            let flat = self.reserve_proto()?;
                            let entry = FlatEntry {
                                wrapper: proto_idx,
                                flat,
                                width,
                                shape,
                            };
                            self.global_flat_protos.insert(name.clone(), entry);
                            Some(entry)
                        }
                        None => None,
                    };
                    members.push((name, proto_idx, flat, captures));
                }
                for (binding, (name, proto_idx, flat, captures)) in bindings.iter().zip(&members) {
                    let closure = match flat {
                        Some(entry) => {
                            self.pending_reserved_proto = Some(entry.flat);
                            let flat_fn = match entry.shape {
                                FlatShape::Tuple => {
                                    self.compile_flat_fun(name, entry.width, binding)?
                                }
                                FlatShape::Curried => {
                                    self.compile_curried_flat_fun(name, binding)?
                                }
                            };
                            check_top_level_closure(name, &flat_fn, entry.flat)?;
                            self.pending_reserved_proto = Some(*proto_idx);
                            match entry.shape {
                                FlatShape::Tuple => self.compile_flat_wrapper(name, *entry)?,
                                FlatShape::Curried => self.compile_fun_binding(binding)?,
                            }
                        }
                        None => {
                            self.pending_reserved_proto = Some(*proto_idx);
                            self.compile_fun_binding(binding)?
                        }
                    };
                    if !captures {
                        check_top_level_closure(name, &closure, *proto_idx)?;
                    }
                    self.emit_make_closure(&closure);
                    self.emit_set_declared_global(name)?;
                    // Setting the global forgets the direct-call target; the
                    // global now holds exactly this function.
                    if closure.n_captures == 0 {
                        self.global_protos.insert(name.clone(), *proto_idx);
                    }
                }
                Ok(())
            }
            DeclKind::Datatype(dt) => self.compile_datatype(dt),
            DeclKind::TypeAlias(_) => Ok(()),
            DeclKind::AbstractType(_) => Ok(()),
            DeclKind::ExportVal {
                public_name,
                internal_name,
                ..
            } => {
                self.compile_expr(&Expr {
                    kind: ExprKind::Var(*internal_name),
                    span: decl.span,
                })?;
                let internal = self.interner.resolve(*internal_name).to_string();
                let entries = self.global_function_entries(&internal);
                let name = self.interner.resolve(*public_name).to_string();
                self.bind_name(&name)?;
                if let Some(entries) = entries {
                    self.alias_global_function(name, entries);
                }
                Ok(())
            }
            DeclKind::Effect(sym, _) => {
                let name = self.interner.resolve(*sym).to_string();
                let tag = checked_u16(self.next_effect_tag, "effects")?;
                self.next_effect_tag += 1;
                self.effect_metadata.push(crate::chunk::EffectMeta {
                    name: name.clone(),
                    tag,
                });
                self.effect_declarations.insert(decl.span, tag);
                if self.in_entry_scope() {
                    self.entry_effect_tags.insert(name.clone(), tag);
                }
                self.effect_tags.insert(name, tag);
                Ok(())
            }
            DeclKind::Import(name) => self
                .compile_named_import(*name)
                .map_err(|error| Self::import_error_at(error, decl.span)),
            DeclKind::ImportWithNames(name, names) => self
                .compile_named_import_with_names(*name, names)
                .map_err(|error| Self::import_error_at(error, decl.span)),
            DeclKind::Signature(_) => {
                unreachable!("signatures must be removed before codegen")
            }
            DeclKind::Structure { .. } => {
                unreachable!("structures must be flattened before codegen")
            }
            DeclKind::Local(locals, body) => {
                let private_start = self.ctx().locals.len();
                self.begin_scope();
                for d in locals {
                    self.compile_decl(d)?;
                }
                let private_end = self.ctx().locals.len();
                for d in body {
                    self.ctx_mut().scope_depth -= 1;
                    self.compile_decl(d)?;
                    self.ctx_mut().scope_depth += 1;
                }
                if self.ctx().locals.len() == private_end {
                    // Depths overlap in nested `local` bodies. Only remove
                    // the slots owned by this block.
                    for _ in private_start..private_end {
                        self.ctx_mut().locals.pop();
                        self.emit(Op::Pop);
                    }
                } else {
                    // Local exports sit above these slots. Hide the private
                    // names now; the enclosing scope reclaims their storage.
                    let enclosing_depth = self.ctx().scope_depth - 1;
                    for local in &mut self.ctx_mut().locals[private_start..private_end] {
                        local.name.clear();
                        local.depth = enclosing_depth;
                    }
                }
                self.ctx_mut().scope_depth -= 1;
                Ok(())
            }
        }
    }

    // ── Local and named import handling ─────────────────────────────

    /// Validate supplied metadata before any module can shadow a namespace.
    fn validate_package_metadata(&self) -> Result<(), CompileError> {
        let extensions = self.loader_options.extensions.package_providers()?;
        if let Some(embedded) = self.loader_options.embedded {
            let mut packages: HashMap<&str, &EmbeddedModule> = HashMap::new();
            let mut modules = HashSet::new();
            for module in embedded.modules {
                let (package, _) = split_import_name(module.import_name)?;
                crate::package::validate_package_name(package)?;
                if extensions.contains_key(package) {
                    return Err(CompileError::codegen(format!(
                        "package name {package} collides between embedded package and extension"
                    )));
                }
                if module.version.is_empty() || module.base_url.is_empty() {
                    return Err(CompileError::codegen(format!(
                        "embedded package {package} needs a locked version and base URL"
                    )));
                }
                for dependency in module.dependencies {
                    crate::package::validate_package_name(dependency)?;
                }
                if !modules.insert(module.import_name) {
                    return Err(CompileError::codegen(format!(
                        "duplicate embedded module {}",
                        module.import_name
                    )));
                }
                if let Some(previous) = packages.insert(package, module)
                    && (previous.version != module.version
                        || previous.base_url != module.base_url
                        || previous.dependencies != module.dependencies)
                {
                    return Err(CompileError::codegen(format!(
                        "embedded package {package} has conflicting owner/dependency metadata"
                    )));
                }
            }
        }
        Ok(())
    }

    fn check_package_dependency(&mut self, import: &str) -> Result<(), CompileError> {
        let Some(owner) = self.source_owner.clone() else {
            return Ok(());
        };
        let Some((package, _, _)) = owner.locked_identity() else {
            return Ok(());
        };
        if let Some(embedded) = self.loader_options.embedded {
            let metadata = embedded
                .modules
                .iter()
                .find(|module| {
                    module
                        .import_name
                        .split_once('.')
                        .is_some_and(|(name, _)| name == package)
                })
                .ok_or_else(|| {
                    CompileError::codegen(format!(
                        "package {package} has no embedded dependency metadata"
                    ))
                })?;
            return owner.check_dependency(import, metadata.dependencies.iter().copied());
        }
        #[cfg(feature = "loader-integrity-blake3")]
        {
            let (lockfile, _) = self.ensure_import_loader(import, None)?;
            let metadata = lockfile.packages.get(package).ok_or_else(|| {
                CompileError::codegen(format!(
                    "package {package} has no locked dependency metadata"
                ))
            })?;
            owner.check_dependency(import, metadata.dependencies.iter().map(String::as_str))
        }
        #[cfg(not(feature = "loader-integrity-blake3"))]
        Err(CompileError::codegen(format!(
            "package {package} needs dependency metadata; enable cargo feature 'loader-integrity-blake3'"
        )))
    }

    #[cfg(feature = "loader-integrity-blake3")]
    fn check_extension_collisions<'a>(
        &self,
        packages: impl Iterator<Item = &'a str>,
    ) -> Result<(), CompileError> {
        for package in packages {
            if self
                .loader_options
                .extensions
                .modules
                .iter()
                .any(|(name, _)| {
                    name.split_once('.')
                        .is_some_and(|(prefix, _)| prefix == package)
                })
            {
                return Err(CompileError::codegen(format!(
                    "package name {package} collides between lockfile and extension"
                )));
            }
        }
        Ok(())
    }

    fn resolve_named_import(&mut self, module_name: &str) -> Result<ResolvedImport, CompileError> {
        let (package_name, leaf_module) = split_import_name(module_name)?;
        if is_internal_builtin_package(package_name) {
            return self.resolve_internal_builtin_import(module_name, leaf_module);
        }
        self.check_package_dependency(module_name)?;
        if package_name == "Proj" {
            return self.resolve_proj_import(module_name, leaf_module);
        }
        if let Some((requires, importer)) = self.importing_extension
            && self.loader_options.extensions.module(module_name).is_none()
        {
            self.check_extension_import(&requires, importer, module_name)?;
        }
        if let Some((import_name, source)) = self.loader_options.extensions.module(module_name) {
            // Check names even for an extension-first entry. Missing or
            // malformed lock diagnostics still belong to the actual library
            // import, which supplies the extension's requires/install guidance.
            // This preflight never loads source or grants dependency authority.
            #[cfg(feature = "loader-integrity-blake3")]
            if self.loader_options.embedded.is_none()
                && self.import_lockfile.is_none()
                && let Some(entry) = self.entry_file.as_deref()
                && let Ok(path) = Compiler::project_lockfile_path(entry)
                && let Ok(text) = std::fs::read_to_string(path)
                && let Ok(table) = toml::from_str::<toml::Table>(&text)
                && let Some(packages) = table.get("packages").and_then(toml::Value::as_table)
            {
                self.check_extension_collisions(packages.keys().map(String::as_str))?;
            }
            return Ok(ResolvedImport::Synthetic {
                import_name,
                display_name: module_name.to_string(),
                source,
                base_dir: self.base_dir.clone(),
                builtin_module: None,
                owner: PackageOwner::extension(
                    self.loader_options
                        .extensions
                        .requires_for(module_name)
                        .map_or(package_name, |requires| requires.extension),
                    package_name,
                ),
            });
        }
        if let Some(embedded) = self.loader_options.embedded {
            return resolve_embedded_module(embedded, module_name, self.importing_extension);
        }
        self.resolve_external_named_import(module_name, package_name, leaf_module)
    }

    /// `Proj` names the package that owns the importing source: a project's
    /// `src/`, or a library/extension package's own namespace. Never the
    /// consuming project from inside a dependency.
    fn resolve_proj_import(
        &mut self,
        module_name: &str,
        module_path: &str,
    ) -> Result<ResolvedImport, CompileError> {
        let Some(owner) = self.source_owner.clone() else {
            return Err(crate::package::missing_project(module_name));
        };
        if let Some(root) = owner.project_source_root() {
            let canonical =
                crate::package::project_module_file(root, module_path, module_name, owner.name())?;
            return Ok(ResolvedImport::File {
                canonical,
                display_name: module_name.to_string(),
                owner: Some(owner.clone()),
            });
        }
        if owner.is_embedded_project() {
            #[cfg(feature = "loader-embedded")]
            if let Some(ScriptProject::Replay(project)) = &self.script_project {
                let (&name, &source) = project.get_key_value(module_name).ok_or_else(|| {
                    CompileError::codegen(format!("missing embedded project module '{module_name}'; rebuild with build-vm --script"))
                })?;
                return Ok(ResolvedImport::Embedded {
                    key: ImportSourceKey::Project(name),
                    owner,
                    display_name: module_name.to_owned(),
                    source,
                    base_dir: PathBuf::new(),
                    module: false,
                });
            }
            return Err(CompileError::codegen(format!(
                "import {module_name}: this sealed artifact does not embed project modules; rebuild it from the project sources"
            )));
        }
        match owner.owned_package_name() {
            // A package's own `Proj` names its published namespace; both
            // spellings select the same owner and module identity.
            Some(package) => {
                let qualified = format!("{package}.{module_path}");
                self.resolve_named_import(&qualified)
            }
            None => Err(CompileError::codegen(format!(
                "import {module_name} cannot resolve: compiler-owned modules do not own Proj"
            ))),
        }
    }

    /// `import`, a library module that the extension module `importer`
    /// imports, is listed in `requires` and available: embedded in a sealed
    /// artifact, or pinned in the project's lockfile. The error names the
    /// extension rather than an import the user never wrote.
    fn check_extension_import(
        &mut self,
        requires: &ExtensionRequires,
        importer: &str,
        import: &str,
    ) -> Result<(), CompileError> {
        let who = extension_module(requires, importer);
        if !requires.imports.contains(&import) {
            return Err(CompileError::codegen(format!(
                "{who} imports {import}, which the extension does not list in its requires; add it to requires in the extension's Extension"
            )));
        }
        match self.loader_options.embedded {
            Some(embedded) if embedded.modules.iter().any(|m| m.import_name == import) => Ok(()),
            Some(_) => Err(CompileError::codegen(format!(
                "{who} needs {import}, which this artifact does not embed; build it with --lock and a lockfile that pins {import}"
            ))),
            None => self.check_locked_for_extension(&who, import),
        }
    }

    #[cfg(feature = "loader-integrity-blake3")]
    fn check_locked_for_extension(&mut self, who: &str, import: &str) -> Result<(), CompileError> {
        let (package, leaf) = split_import_name(import)?;
        let entry = self.entry_file.as_deref();
        if !entry.is_some_and(|entry| find_project_manifest_path(entry).is_some()) {
            let script = entry.map_or("this program".to_string(), |e| e.display().to_string());
            return Err(CompileError::codegen(format!(
                "{who} needs {import}, which comes from a project's lockfile, but {script} has no hiko.toml in or above its directory; create one that declares {package} {PACKAGE_ENTRY_AND_INSTALL}"
            )));
        }
        let (lockfile, lockfile_path) =
            self.ensure_import_loader(import, Some(package))
                .map_err(|e| {
                    CompileError::codegen(format!("{who} needs {import}: {}", codegen_message(e)))
                })?;
        if lockfile
            .packages
            .get(package)
            .is_some_and(|p| p.modules.contains_key(leaf))
        {
            Ok(())
        } else {
            Err(CompileError::codegen(format!(
                "{who} needs {import}, which {} does not pin; {}",
                lockfile_path.display(),
                declare_package_fix(package)
            )))
        }
    }

    #[cfg(not(feature = "loader-integrity-blake3"))]
    fn check_locked_for_extension(&mut self, who: &str, import: &str) -> Result<(), CompileError> {
        Err(CompileError::codegen(format!(
            "{who} needs {import}, but this build cannot load library modules; enable cargo feature 'loader-integrity-blake3'"
        )))
    }

    /// Remote imports need the verified loader; `loader-integrity-blake3`
    /// enables `loader-http` and `loader-named-imports` too.
    #[cfg(not(feature = "loader-integrity-blake3"))]
    fn resolve_external_named_import(
        &mut self,
        module_name: &str,
        _package_name: &str,
        _leaf_module: &str,
    ) -> Result<ResolvedImport, CompileError> {
        Err(CompileError::codegen(format!(
            "named remote import '{module_name}' is not available in this build; enable cargo feature 'loader-integrity-blake3'"
        )))
    }

    #[cfg(feature = "loader-integrity-blake3")]
    fn resolve_external_named_import(
        &mut self,
        module_name: &str,
        package_name: &str,
        leaf_module: &str,
    ) -> Result<ResolvedImport, CompileError> {
        let bundled = self.loader_options.bundled.clone();
        let local_package_root = self.loader_options.local_package_root.clone();
        let extension = self.importing_extension;
        let load_failed =
            |fix: &'static str| move |e| in_extension_module(extension, module_name, fix, e);
        let (lockfile, lockfile_path) = self.ensure_import_loader(module_name, None)?;
        let package = lockfile.packages.get(package_name).ok_or_else(|| {
            CompileError::codegen(format!(
                "package '{package_name}' for named import '{module_name}' not found in {}; {}",
                lockfile_path.display(),
                declare_package_fix(package_name)
            ))
        })?;
        let expected_hash = package.modules.get(leaf_module).ok_or_else(|| {
            CompileError::codegen(format!(
                "module '{leaf_module}' in package '{package_name}' for named import '{module_name}' not found in {}; {}",
                lockfile_path.display(),
                declare_package_fix(package_name)
            ))
        })?;
        let expected_hash = normalize_blake3(expected_hash);
        let owner = PackageOwner::locked(package_name, &package.version, &package.base_url);

        if let Some(root) = &local_package_root
            && let Some(local_path) = crate::package::local_package_module_file(
                root,
                package_name,
                &package.version,
                leaf_module,
                module_name,
            )
            .map_err(load_failed(REPAIR_MODULE_FILE))?
        {
            let source = std::fs::read_to_string(&local_path)
                .map_err(|e| {
                    CompileError::codegen(format!(
                        "cannot read local module '{}': {e}",
                        local_path.display()
                    ))
                })
                .map_err(load_failed(REPAIR_MODULE_FILE))?;
            verify_blake3(
                source.as_bytes(),
                &expected_hash,
                &format!(
                    "local named import '{module_name}' ({})",
                    local_path.display()
                ),
            )
            .map_err(load_failed(HASH_DIFFERS_FROM_PIN))?;
            let canonical = std::fs::canonicalize(&local_path).unwrap_or(local_path);
            return Ok(ResolvedImport::Verified {
                path: Some(canonical),
                display_name: module_name.to_string(),
                source,
                owner,
            });
        }

        if let Some(catalog) = bundled {
            let matches = match package.bundled.get() {
                Some(&matches) => matches,
                None => {
                    let matches = catalog
                        .matches_bundle(
                            &owner,
                            module_name,
                            &package.dependencies,
                            &package.modules,
                        )
                        .map_err(load_failed(""))?;
                    let _ = package.bundled.set(matches);
                    matches
                }
            };
            if matches {
                let module = catalog
                    .resolve(Some(&owner), module_name)
                    .map_err(load_failed(HASH_DIFFERS_FROM_PIN))?;
                let source = module
                    .read_source()
                    .map_err(|error| {
                        const FIX: &str = "replace or rebuild the distribution";
                        if extension.is_some() {
                            load_failed(FIX)(error)
                        } else {
                            CompileError::codegen(format!("{}; {FIX}", codegen_message(error)))
                        }
                    })?
                    .into_owned();
                return Ok(ResolvedImport::Verified {
                    path: None,
                    display_name: module_name.to_string(),
                    source,
                    owner,
                });
            }
        }

        let module_url = format!(
            "{}/modules/{}.hml",
            package.base_url.trim_end_matches('/'),
            crate::package::module_file(leaf_module)?
                .with_extension("")
                .to_string_lossy()
                .replace('\\', "/")
        );
        let cache_dir = match &self.module_cache_dir {
            Some(dir) => dir,
            None => self
                .module_cache_dir
                .insert(default_module_cache_dir().map_err(load_failed(""))?),
        };
        let cache_path = module_cache_path(cache_dir, &module_url, &expected_hash);

        let cache_failed = |error| match extension {
            Some(_) => load_failed(INSTALL_MODULE_CACHE)(error),
            None => CompileError::codegen(format!(
                "{}; {INSTALL_MODULE_CACHE}",
                codegen_message(error)
            )),
        };
        let source = std::fs::read_to_string(&cache_path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                cache_failed(CompileError::codegen(format!(
                    "named import '{module_name}' is missing from module cache '{}'",
                    cache_path.display()
                )))
            } else {
                load_failed(REPAIR_MODULE_FILE)(CompileError::codegen(format!(
                    "cannot read cached module '{}': {e}",
                    cache_path.display()
                )))
            }
        })?;
        verify_blake3(
            source.as_bytes(),
            &expected_hash,
            &format!(
                "cached named import '{module_name}' ({})",
                cache_path.display()
            ),
        )
        .map_err(cache_failed)?;
        Ok(ResolvedImport::Verified {
            path: Some(cache_path),
            display_name: module_name.to_string(),
            source,
            owner,
        })
    }

    fn resolve_internal_builtin_import(
        &self,
        module_name: &str,
        leaf_module: &str,
    ) -> Result<ResolvedImport, CompileError> {
        let module = checked_builtin_module(
            module_name,
            leaf_module,
            self.source_owner.as_ref(),
            self.source_label.as_deref().unwrap_or("entry module"),
            self.allow_ownerless_builtins,
        )
        .map_err(|error| match error {
            // Imported lexers share file id 0. Never draw their spans on the entry.
            CompileError::Type(error) if self.source_label.is_some() => {
                CompileError::codegen(error.message)
            }
            other => other,
        })?;
        Ok(ResolvedImport::Synthetic {
            import_name: module.import_name,
            display_name: module_name.to_string(),
            source: module.source,
            base_dir: self.base_dir.clone(),
            builtin_module: Some(module),
            owner: PackageOwner::builtin(),
        })
    }

    #[cfg(feature = "loader-integrity-blake3")]
    fn ensure_import_loader(
        &mut self,
        module_name: &str,
        needed_package: Option<&str>,
    ) -> Result<(&ImportLockfile, &PathBuf), CompileError> {
        if self.import_lockfile.is_none() {
            let entry_file = self.entry_file.as_ref().ok_or_else(|| {
                CompileError::codegen(format!(
                    "named import '{module_name}' requires file-based compilation context"
                ))
            })?;
            let loader_config = load_import_loader_config(entry_file, needed_package)?;
            let lockfile_path = &loader_config.lockfile_path;
            let lockfile = read_lockfile(lockfile_path)?;
            self.check_extension_collisions(lockfile.packages.keys().map(String::as_str))?;
            validate_lockfile_against_manifest(
                &lockfile,
                lockfile_path,
                &loader_config,
                needed_package,
            )?;
            self.import_lockfile = Some(lockfile);
            self.import_lockfile_path = Some(loader_config.lockfile_path.clone());
            // Don't require HOME for a bundled package. Resolve the default
            // only if resolution actually reaches the external cache.
            self.module_cache_dir = match (
                &self.loader_options.cache_dir,
                loader_config.manifest.defaults.lib_cache.as_deref(),
            ) {
                (Some(dir), _) => Some(dir.clone()),
                (None, None) if self.loader_options.bundled.is_some() => None,
                (None, dir) => Some(project_module_cache_dir(&loader_config.manifest_path, dir)?),
            };
        }
        let lockfile = self.import_lockfile.as_ref().unwrap();
        let lockfile_path = self.import_lockfile_path.as_ref().unwrap();
        Ok((lockfile, lockfile_path))
    }

    /// Pass 1: type-check a single declaration (handles `use` recursively)
    fn infer_decl_pass(&mut self, decl: &Decl) -> Result<(), CompileError> {
        match &decl.kind {
            DeclKind::Import(name) => self
                .infer_named_import(*name)
                .map_err(|error| Self::import_error_at(error, decl.span)),
            DeclKind::ImportWithNames(name, names) => self
                .infer_named_import_with_names(*name, names)
                .map_err(|error| Self::import_error_at(error, decl.span)),
            DeclKind::Signature(_) => {
                unreachable!("signatures must be removed before inference pass")
            }
            DeclKind::Structure { .. } => {
                unreachable!("structures must be flattened before inference pass")
            }
            DeclKind::AbstractType(_) | DeclKind::ExportVal { .. } => {
                self.infer_ctx.infer_decl(decl)?;
                Ok(())
            }
            DeclKind::Local(locals, body) => {
                // One declaration for overloaded operators, like `local` in
                // the type checker.
                self.infer_ctx.begin_declaration();
                self.infer_ctx.begin_local_scope();
                let result = locals.iter().try_for_each(|d| self.infer_decl_pass(d));
                self.infer_ctx.begin_local_exports();
                let result =
                    result.and_then(|()| body.iter().try_for_each(|d| self.infer_decl_pass(d)));
                self.infer_ctx.end_local_scope(result.is_ok());
                let ended = self.infer_ctx.end_declaration(result.is_ok());
                result?;
                Ok(ended?)
            }
            _ => {
                self.infer_ctx.infer_decl(decl)?;
                Ok(())
            }
        }
    }

    fn import_error_at(error: CompileError, span: Span) -> CompileError {
        match error {
            CompileError::Type(mut error) if error.span == Span::dummy() => {
                error.span = span;
                CompileError::Type(error)
            }
            error => error,
        }
    }

    /// The extension whose module `key` is, with that module's name.
    fn extension_of(&self, key: &ImportKey) -> Option<(ExtensionRequires, &'static str)> {
        match &key.source {
            ImportSourceKey::Synthetic(name) => self
                .loader_options
                .extensions
                .requires_for(name)
                .map(|requires| (requires, *name)),
            _ => None,
        }
    }

    fn install_inferred_import(&mut self, key: &ImportKey) -> Result<(), CompileError> {
        let interface = self
            .imported_programs
            .get(key)
            .ok_or_else(|| CompileError::codegen("missing inferred import interface"))?
            .interface
            .clone();
        self.infer_ctx
            .install_source_interface(&interface, Span::dummy())?;
        Ok(())
    }

    fn install_extension_basis(&mut self) -> Result<(), CompileError> {
        let Some((requires, _)) = self.importing_extension else {
            return Ok(());
        };
        for provenance in &self.loader_options.extensions.provenance {
            if provenance.extension != requires.extension {
                continue;
            }
            for name in &provenance.types {
                self.require_unique_extension_owner("type", name, |p| &p.types)?;
                if !self.loader_options.extensions.types.contains(name) {
                    return Err(CompileError::codegen(format!(
                        "unknown extension-owned type '{name}'"
                    )));
                }
                self.infer_ctx
                    .add_opaque_type(name)
                    .map_err(CompileError::codegen)?;
            }
            for name in &provenance.builtins {
                self.require_unique_extension_owner("builtin", name, |p| &p.builtins)?;
                let (_, signature) = self
                    .loader_options
                    .extensions
                    .builtins
                    .iter()
                    .find(|(member, _)| member == name)
                    .ok_or_else(|| {
                        CompileError::codegen(format!("unknown extension-owned builtin '{name}'"))
                    })?;
                self.infer_ctx
                    .bind_extension_builtin(name, *signature)
                    .map_err(CompileError::codegen)?;
            }
        }
        Ok(())
    }

    fn require_unique_extension_owner(
        &self,
        kind: &str,
        name: &str,
        members: fn(&ExtensionProvenance) -> &Vec<&'static str>,
    ) -> Result<(), CompileError> {
        let owners = self
            .loader_options
            .extensions
            .provenance
            .iter()
            .filter(|owner| members(owner).contains(&name))
            .count();
        if owners != 1 {
            return Err(CompileError::codegen(format!(
                "ambiguous extension-owned {kind} '{name}'"
            )));
        }
        Ok(())
    }

    fn is_authorized_raw_builtin(&self, name: &str) -> bool {
        if self.is_private_builtin(name) {
            return true;
        }
        if self.codegen_source_id.is_none() {
            return self.loader_options.extensions.has_builtin(name);
        }
        self.importing_extension.is_some_and(|(requires, _)| {
            self.loader_options
                .extensions
                .provenance
                .iter()
                .any(|owner| {
                    owner.extension == requires.extension && owner.builtins.contains(&name)
                })
        })
    }

    fn swap_codegen_names(&mut self, names: &mut CodegenNames) {
        std::mem::swap(&mut self.codegen_source_id, &mut names.source_id);
        std::mem::swap(&mut self.global_bindings, &mut names.bindings);
        std::mem::swap(&mut self.global_versions, &mut names.versions);
        std::mem::swap(&mut self.global_protos, &mut names.protos);
        std::mem::swap(&mut self.global_flat_protos, &mut names.flat_protos);
        std::mem::swap(&mut self.constructor_tags, &mut names.constructors);
        std::mem::swap(&mut self.constructor_arities, &mut names.arities);
        std::mem::swap(&mut self.effect_tags, &mut names.effects);
        std::mem::swap(
            &mut self.effect_declarations,
            &mut names.effect_declarations,
        );
    }

    fn export_codegen_interface(
        &mut self,
        interface: &SourceInterface,
    ) -> Result<CodegenInterface, CompileError> {
        let mut exported = CodegenInterface::default();
        for name in interface.value_names() {
            let storage = self
                .global_bindings
                .get(name)
                .ok_or_else(|| CompileError::codegen(format!("missing codegen export '{name}'")))?;
            self.infer_ctx
                .charge_interface_work(8 * (1 + name.len() + storage.len()), Span::dummy())?;
            // A cached interface may be installed in a later source. Its
            // storage cannot be recycled by a caller shadowing this alias.
            if let Some(&slot) = self.global_slots.get(storage) {
                self.pinned_global_slots.insert(slot);
            }
            exported.bindings.insert(name.to_string(), storage.clone());
            if let Some(&proto) = self.global_protos.get(name) {
                exported.protos.insert(name.to_string(), proto);
            }
            if let Some(&flat) = self.global_flat_protos.get(name) {
                exported.flat_protos.insert(name.to_string(), flat);
            }
            if let Some(&tag) = self.constructor_tags.get(name) {
                exported.constructors.insert(name.to_string(), tag);
            }
            if let Some(&arity) = self.constructor_arities.get(name) {
                exported.arities.insert(name.to_string(), arity);
            }
        }
        for (name, declaration_span) in interface.effect_declarations() {
            let tag = self
                .effect_declarations
                .get(&declaration_span)
                .ok_or_else(|| CompileError::codegen(format!("missing codegen effect '{name}'")))?;
            self.infer_ctx
                .charge_interface_work(1 + name.len(), Span::dummy())?;
            exported.effects.insert(name.to_string(), *tag);
        }
        Ok(exported)
    }

    fn install_codegen_interface(
        &mut self,
        interface: &CodegenInterface,
    ) -> Result<(), CompileError> {
        // Reserve the complete installation before publishing any aliases.
        for (name, storage) in &interface.bindings {
            self.infer_ctx
                .charge_interface_work(8 * (1 + name.len() + storage.len()), Span::dummy())?;
        }
        for name in interface.effects.keys() {
            self.infer_ctx
                .charge_interface_work(1 + name.len(), Span::dummy())?;
        }
        for (name, storage) in &interface.bindings {
            self.global_bindings.insert(name.clone(), storage.clone());
            self.global_protos.remove(name);
            self.global_flat_protos.remove(name);
            if let Some(&proto) = interface.protos.get(name) {
                self.global_protos.insert(name.clone(), proto);
            }
            if let Some(&flat) = interface.flat_protos.get(name) {
                self.global_flat_protos.insert(name.clone(), flat);
            }
            if let Some(&tag) = interface.constructors.get(name) {
                self.constructor_tags.insert(name.clone(), tag);
            }
            if let Some(&arity) = interface.arities.get(name) {
                self.constructor_arities.insert(name.clone(), arity);
            }
        }
        for (name, &tag) in &interface.effects {
            if self.in_entry_scope() {
                self.entry_effect_tags.insert(name.clone(), tag);
            }
            self.effect_tags.insert(name.clone(), tag);
        }
        Ok(())
    }

    fn in_entry_scope(&self) -> bool {
        self.codegen_source_id.is_none()
            && self.func_stack.len() == 1
            && self.ctx().scope_depth == 0
    }

    /// Pass 1 for imported source: load, parse, desugar, infer, and cache.
    fn infer_import_source(&mut self, import: ResolvedImport) -> Result<(), CompileError> {
        let key = import.key();
        let display_name = import.display_name().to_string();
        let is_remote = import.is_remote();
        let builtin_module = match &import {
            ResolvedImport::Synthetic { builtin_module, .. } => *builtin_module,
            _ => None,
        };
        if self.loading_imports.contains(&key) {
            return Err(CompileError::codegen(format!(
                "circular import detected while loading '{display_name}'"
            )));
        }

        #[cfg(feature = "loader-embedded")]
        if let Some(ScriptProject::Discover(inventory)) = &self.script_project
            && let ResolvedImport::File { canonical, .. } = &import
            && let Some(previous) = inventory.get(canonical)
            && previous.import_name != display_name
        {
            return Err(CompileError::codegen(format!(
                "inconsistent project source for {display_name}"
            )));
        }
        let already_inferred = self.imported_programs.contains_key(&key);
        if already_inferred && !is_remote {
            return self.install_inferred_import(&key);
        }

        let (source, imported_base_dir) = import.load_source()?;
        let tokens = Lexer::new(&source, 0).tokenize().map_err(|e| {
            CompileError::codegen(format!("lex error in '{display_name}': {}", e.message))
        })?;
        #[cfg(feature = "loader-embedded")]
        if let Some(ScriptProject::Discover(inventory)) = &mut self.script_project
            && let ResolvedImport::File { canonical, .. } = &import
        {
            inventory.insert(
                canonical.clone(),
                ProjectSource {
                    import_name: display_name.clone(),
                    blake3: blake3_hex(source.as_bytes()),
                    source: source.into_owned(),
                },
            );
        }
        // Check every pinned source before parsing or reusing inference. A
        // token scan reaches nested declarations even when inference does not.
        if is_remote && let Some(path) = first_use_path(&tokens) {
            return Err(remote_use_refused(path));
        }
        if already_inferred {
            return self.install_inferred_import(&key);
        }

        // Use the same interner for import parsing so symbols are shared
        let import_interner = std::mem::take(&mut self.interner);
        let mut parser = Parser::with_interner(tokens, import_interner);
        let program = match parser.parse_program() {
            Ok(program) => program,
            Err(error) => {
                self.interner = parser.into_interner();
                self.infer_ctx.interner = self.interner.clone();
                return Err(CompileError::codegen(format!(
                    "parse error in '{display_name}': {}",
                    error.message
                )));
            }
        };

        // Compiler-owned modules alias raw builtins under their own member
        // names; those names must resolve to the builtins, not the members.
        let program = match builtin_module {
            Some(_) => {
                let mut program = program;
                if self.reserved_builtin_names.is_none() {
                    self.reserved_builtin_names = Some(
                        hiko_builtin_meta::builtins()
                            .map(|meta| program.interner.intern(meta.name))
                            .collect(),
                    );
                }
                let reserved = self.reserved_builtin_names.as_ref().unwrap();
                hiko_syntax::desugar::desugar_program_reserving(program, reserved)
            }
            None => hiko_syntax::desugar::desugar_program(program),
        };
        let program = hiko_syntax::constfold::fold_program(program);
        self.interner = program.interner;
        self.infer_ctx.interner = self.interner.clone();
        let desugared = program.decls;

        self.loading_imports.insert(key.clone());
        let old_base = self.base_dir.clone();
        self.base_dir = imported_base_dir.clone();
        let old_extension = self.importing_extension;
        let old_owner = self.source_owner.clone();
        self.source_owner = key.owner.clone();
        // None inside a library module: its own imports are not the
        // extension's.
        self.importing_extension = self.extension_of(&key);

        // The module's declarations are top-level ones of their own, even
        // when a `use` inside `local` brings it in.
        let source_id = self.next_source_id;
        self.next_source_id += 1;
        let source_label = match (
            display_name.strip_prefix("Proj."),
            key.owner.as_ref().and_then(PackageOwner::locked_identity),
        ) {
            (Some(suffix), Some((owner, _, _))) => format!("{owner}.{suffix}"),
            _ => display_name.clone(),
        };
        self.infer_ctx
            .set_source_label(source_id, source_label.clone());
        let old_label = self.source_label.replace(source_label);
        // Only the module of the locked package that owns a native layout may
        // declare it.
        let package = key
            .owner
            .as_ref()
            .and_then(PackageOwner::locked_identity)
            .map(|(name, _, _)| name);
        let canonical_module = hiko_builtin_meta::canonical_layout_module(&display_name, package)
            .filter(|_| is_remote);
        let mut importer_names = SourceNames::for_source(
            if builtin_module.is_some() {
                None
            } else {
                Some(source_id)
            },
            canonical_module,
        );
        self.infer_ctx.swap_source_names(&mut importer_names);
        let importer = self.infer_ctx.suspend_declaration();
        let importer_codegen = std::mem::take(&mut self.infer_ctx.codegen);
        let result = self
            .install_extension_basis()
            .and_then(|()| {
                if let Some(module) = builtin_module {
                    // Only this embedded source may fill runtime type reservations.
                    // User declarations and imports still use ordinary inference.
                    self.infer_ctx
                        .infer_builtin_module(module, &desugared)
                        .map_err(CompileError::from)
                } else {
                    desugared.iter().try_for_each(|d| self.infer_decl_pass(d))
                }
            })
            .and_then(|()| {
                self.infer_ctx
                    .export_source_interface(source_id, &desugared)
                    .map(Arc::new)
                    .map_err(CompileError::from)
            });
        let codegen = std::mem::replace(&mut self.infer_ctx.codegen, importer_codegen);
        self.infer_ctx.resume_declaration(importer);
        self.infer_ctx.swap_source_names(&mut importer_names);

        self.importing_extension = old_extension;
        self.source_owner = old_owner;
        let source_label = std::mem::replace(&mut self.source_label, old_label).unwrap();
        self.base_dir = old_base;
        self.loading_imports.remove(&key);

        let interface = result?;
        self.imported_programs.insert(
            key,
            CachedImportedProgram {
                source_label,
                base_dir: imported_base_dir,
                decls: desugared,
                builtin_module,
                codegen,
                source_id,
                interface,
                codegen_interface: None,
            },
        );
        self.install_inferred_import(&import.key())
    }

    fn infer_named_import(&mut self, module_name: Symbol) -> Result<(), CompileError> {
        let module_name = self.interner.resolve(module_name).to_string();
        let resolved = self.resolve_named_import(&module_name)?;
        self.infer_import_source(resolved)
    }

    fn infer_named_import_with_names(
        &mut self,
        module_name: Symbol,
        names: &[ImportSelector],
    ) -> Result<(), CompileError> {
        let module_name_str = self.interner.resolve(module_name).to_string();

        // First, import and infer the module normally
        let resolved = self.resolve_named_import(&module_name_str)?;
        let key = resolved.key();
        self.infer_import_source(resolved)?;
        let interface = self.imported_programs[&key].interface.clone();

        // Exposures select entries from this imported signature, even when
        // another source uses the same structure spelling in the caller.
        let mut seen_exposed = HashSet::new();
        for selector in names {
            let (symbol, span, is_type) = match *selector {
                ImportSelector::Type(name, span) => (name, span, true),
                ImportSelector::Value(name, span) => (name, span, false),
            };
            let name = self.interner.resolve(symbol);
            if !seen_exposed.insert((symbol, is_type)) {
                let kind = if is_type { "type" } else { "import name" };
                return Err(TypeError {
                    message: format!(
                        "duplicate exposed {kind} '{name}' in import '{module_name_str}'"
                    ),
                    span,
                }
                .into());
            }
            if is_type {
                self.infer_ctx
                    .bind_source_type(&interface, &module_name_str, name, span)?;
                continue;
            }
            let exported = self.exposed_import_name(&interface, &module_name_str, name)?;
            if self.infer_ctx.has_constructor(name) || self.infer_ctx.has_value(name) {
                return Err(CompileError::codegen(format!(
                    "exposed import name '{}' from '{}' conflicts with an existing binding; use the qualified name instead",
                    name, module_name_str
                )));
            }
            self.infer_ctx
                .bind_source_alias(&interface, exported, name)?;
        }
        Ok(())
    }

    /// Pass 2: initialize each source once, then install its public storage
    /// aliases in every caller, including dependency/diamond cache hits.
    fn compile_import_source(&mut self, key: ImportKey) -> Result<(), CompileError> {
        if let Some(interface) = self
            .imported_programs
            .get(&key)
            .and_then(|cached| cached.codegen_interface.clone())
        {
            return self.install_codegen_interface(&interface);
        }
        let mut cached = self.imported_programs.remove(&key).ok_or_else(|| {
            CompileError::codegen(format!("import not found during compilation: {key:?}"))
        })?;
        let old_base = std::mem::replace(&mut self.base_dir, cached.base_dir.clone());
        let old_extension = self.importing_extension;
        let old_owner = std::mem::replace(&mut self.source_owner, key.owner.clone());
        self.importing_extension = self.extension_of(&key);
        let old_label = self
            .source_label
            .replace(std::mem::take(&mut cached.source_label));
        let old_builtin = std::mem::replace(&mut self.compiling_builtin, cached.builtin_module);
        let mut caller_names = CodegenNames {
            source_id: Some(cached.source_id),
            ..Default::default()
        };
        self.swap_codegen_names(&mut caller_names);
        std::mem::swap(&mut self.infer_ctx.codegen, &mut cached.codegen);
        let frame_count = self.func_stack.len();
        let local_count = self.ctx().locals.len();
        let old_depth = self.ctx().scope_depth;
        let result = cached
            .decls
            .iter()
            .try_for_each(|decl| self.compile_decl(decl))
            .and_then(|()| {
                self.export_codegen_interface(&cached.interface)
                    .map(Arc::new)
            });
        // Visibility is restored even when a failed function left a frame or
        // scope open. Arena allocations/work are intentionally not refunded.
        self.func_stack.truncate(frame_count);
        self.ctx_mut().locals.truncate(local_count);
        self.ctx_mut().scope_depth = old_depth;
        std::mem::swap(&mut self.infer_ctx.codegen, &mut cached.codegen);
        self.swap_codegen_names(&mut caller_names);
        self.compiling_builtin = old_builtin;
        cached.source_label = std::mem::replace(&mut self.source_label, old_label).unwrap();
        self.importing_extension = old_extension;
        self.source_owner = old_owner;
        self.base_dir = old_base;
        if let Ok(interface) = &result {
            cached.codegen_interface = Some(interface.clone());
        }
        self.imported_programs.insert(key.clone(), cached);
        let interface = result?;
        self.install_codegen_interface(&interface)
    }

    fn compile_named_import(&mut self, module_name: Symbol) -> Result<(), CompileError> {
        let module_name = self.interner.resolve(module_name).to_string();
        let resolved = self.resolve_named_import(&module_name)?;
        self.compile_import_source(resolved.key())
    }

    fn compile_named_import_with_names(
        &mut self,
        module_name: Symbol,
        names: &[ImportSelector],
    ) -> Result<(), CompileError> {
        // First compile the module normally
        let module_name_str = self.interner.resolve(module_name).to_string();
        let resolved = self.resolve_named_import(&module_name_str)?;
        let key = resolved.key();
        self.compile_import_source(key.clone())?;
        let cached = &self.imported_programs[&key];
        let interface = cached.interface.clone();
        let codegen = cached
            .codegen_interface
            .clone()
            .ok_or_else(|| CompileError::codegen("missing codegen interface for exposed import"))?;
        for &selector in names {
            let ImportSelector::Value(symbol, _) = selector else {
                continue;
            };
            let name = self.interner.resolve(symbol).to_string();
            let exported = self.exposed_import_name(&interface, &module_name_str, &name)?;
            let storage = codegen.bindings.get(exported).ok_or_else(|| {
                CompileError::codegen(format!("missing storage for exported binding '{exported}'"))
            })?;
            // Use this signature entry's storage/metadata, never caller lookup.
            let slot = self.global_slots.get(storage).copied().ok_or_else(|| {
                CompileError::codegen(format!("missing slot for exported binding '{exported}'"))
            })?;
            self.emit(Op::GetGlobal);
            self.emit_u16(slot);
            self.emit_set_global(&name)?;
            if let Some(&tag) = codegen.constructors.get(exported) {
                self.constructor_tags.insert(name.clone(), tag);
            }
            if let Some(&arity) = codegen.arities.get(exported) {
                self.constructor_arities.insert(name.clone(), arity);
            }
            if let Some(&proto_idx) = codegen.protos.get(exported) {
                self.global_protos.insert(name.clone(), proto_idx);
            }
            if let Some(&flat) = codegen.flat_protos.get(exported) {
                self.global_flat_protos.insert(name, flat);
            }
        }
        Ok(())
    }

    fn exposed_import_name<'a>(
        &self,
        interface: &'a SourceInterface,
        module: &str,
        name: &str,
    ) -> Result<&'a str, CompileError> {
        // A fallback search of this signature is bounded by the same sticky
        // budget as interface installation; no uncharged caller-wide search.
        self.infer_ctx.charge_interface_work(
            1 + name.len() + interface.value_names().count(),
            Span::dummy(),
        )?;
        interface
            .exposed_value_name(name)
            .map_err(|error| CompileError::codegen(format!("import '{module}' {error}")))
    }

    fn compile_binding_pattern(&mut self, pat: &Pat) -> Result<(), CompileError> {
        match &pat.kind {
            PatKind::Var(sym) => {
                let name = self.interner.resolve(*sym).to_string();
                self.bind_name(&name)?;
                Ok(())
            }
            PatKind::Wildcard => {
                self.emit(Op::Pop);
                Ok(())
            }
            PatKind::Tuple(_) | PatKind::Record(_) => {
                let items = self.product_items(pat);
                self.compile_product_binding(items)
            }
            PatKind::Paren(p) | PatKind::Ann(p, _) => self.compile_binding_pattern(p),
            _ => Err(CompileError::codegen(format!(
                "unsupported pattern in binding: {:?}",
                pat.kind
            ))),
        }
    }

    /// A tuple or record pattern's subpatterns, in runtime field order.
    fn product_items<'p>(&self, pat: &'p Pat) -> Vec<&'p Pat> {
        match &pat.kind {
            PatKind::Tuple(pats) => pats.iter().collect(),
            PatKind::Record(fields) => record_order(fields, &self.interner)
                .into_iter()
                .map(|i| &fields[i].value)
                .collect(),
            _ => unreachable!("not a product pattern"),
        }
    }

    fn compile_product_binding(&mut self, patterns: Vec<&Pat>) -> Result<(), CompileError> {
        let slot = self.add_local(String::new());
        for (i, pat) in patterns.into_iter().enumerate() {
            self.emit_local_field(slot, i)?;
            self.compile_binding_pattern(pat)?;
        }
        // Top-level fields became globals; local fields stay until scope end.
        if self.ctx().scope_depth == 0 {
            self.ctx_mut().locals.pop();
            self.emit(Op::Pop);
        }
        Ok(())
    }

    fn compile_datatype(&mut self, dt: &DatatypeDecl) -> Result<(), CompileError> {
        for (i, con) in dt.constructors.iter().enumerate() {
            let con_name = self.interner.resolve(con.name).to_string();
            let tag = checked_u16(i, "datatype constructors")?;
            let has_payload = con.payload.is_some();
            self.constructor_tags.insert(con_name.clone(), tag);
            self.constructor_arities
                .insert(con_name.clone(), u8::from(has_payload));

            if has_payload {
                self.push_new_function(Some(con_name.clone()));
                self.add_local("_arg".to_string());
                self.emit_get_local(0);
                self.emit(Op::MakeData);
                self.emit_u16(tag);
                self.emit_u8(1);
                self.emit(Op::Return);
                self.finish_function()?;
            } else {
                self.emit(Op::MakeData);
                self.emit_u16(tag);
                self.emit_u8(0);
            }
            self.bind_name(&con_name)?;
            if has_payload {
                self.register_global_proto(&con_name);
            }
        }
        Ok(())
    }

    // ── Functions ────────────────────────────────────────────────────

    /// Compile the function of one `fun` binding. The closure is not created
    /// yet; the caller emits it.
    fn compile_fun_binding(
        &mut self,
        binding: &FunBinding,
    ) -> Result<PendingClosure, CompileError> {
        let name = self.interner.resolve(binding.name).to_string();
        if let Some(clause) = simple_clause(binding) {
            return self.compile_curried_fn(Some(&name), &clause.pats, 0, &clause.body);
        }
        let arity = binding.clauses[0].pats.len();
        self.compile_clausal_fn_inner(Some(&name), arity, 0, &binding.clauses)
    }

    /// The flat entry of a function that takes one tuple of `width`
    /// components: one parameter slot per component, each clause matching
    /// its components against them.
    fn compile_flat_fun(
        &mut self,
        name: &str,
        width: usize,
        binding: &FunBinding,
    ) -> Result<PendingClosure, CompileError> {
        self.push_new_function(Some(name.to_string()));
        self.ctx_mut().arity = checked_u8(width, "tuple parameter components")?;
        for i in 0..width {
            self.add_local(format!("_arg{i}"));
        }
        self.begin_scope();
        let branches: Vec<_> = binding
            .clauses
            .iter()
            .map(|clause| {
                let components = tuple_components(&clause.pats[0])
                    .expect("flat_tuple_width checked every clause");
                let parts = (0u16..).zip(components.iter()).collect();
                (parts, &clause.body)
            })
            .collect();
        self.compile_multi_case_branches(&branches, true)?;
        self.end_scope_keep_result();
        self.emit(Op::Return);
        self.finish_function_proto()
    }

    /// The flat entry of a single-clause curried function: one parameter
    /// slot per argument, then the body, as in its innermost closure.
    fn compile_curried_flat_fun(
        &mut self,
        name: &str,
        binding: &FunBinding,
    ) -> Result<PendingClosure, CompileError> {
        let clause = &binding.clauses[0];
        self.push_new_function(Some(name.to_string()));
        self.ctx_mut().arity = checked_u8(clause.pats.len(), "curried parameters")?;
        for pat in &clause.pats {
            self.add_local(simple_pat_name(pat, &self.interner));
        }
        self.compile_expr_tail(&clause.body)?;
        self.emit(Op::Return);
        self.finish_function_proto()
    }

    /// The ordinary entry of a flattened function, for calls that pass a
    /// tuple value: take it apart and call the flat entry.
    fn compile_flat_wrapper(
        &mut self,
        name: &str,
        entry: FlatEntry,
    ) -> Result<PendingClosure, CompileError> {
        self.push_new_function(Some(name.to_string()));
        self.add_local("_arg".to_string());
        for i in 0..entry.width {
            self.emit_field_extract(0, i)?;
        }
        self.emit(Op::TailCallDirect);
        self.emit_u16(entry.flat);
        self.emit(Op::Return);
        self.finish_function_proto()
    }

    /// Compile a recursive group of local functions: `fun f ... and g ...`
    /// or `val rec f = fn ...` inside a `let`, `local` or function body.
    ///
    /// The names are bound to local slots before the bodies are compiled, so
    /// a body that refers to a member captures that slot. The closures do not
    /// exist when the slots are captured, so the slots are not read at run
    /// time: those captures become group references of one
    /// `MakeRecClosures` that creates all members and points them at each
    /// other. A group whose bodies never refer to a member uses plain
    /// `MakeClosure`, as before.
    fn compile_local_rec_group(
        &mut self,
        names: Vec<String>,
        mut compile_member: impl FnMut(&mut Self, usize) -> Result<PendingClosure, CompileError>,
    ) -> Result<(), CompileError> {
        let first_slot = self.ctx().locals.len();
        let n = names.len();
        for name in names {
            self.add_local(name);
        }
        let group = first_slot..first_slot + n;
        let mut members = Vec::with_capacity(n);
        for i in 0..n {
            self.pending_self_callable = true;
            members.push(compile_member(self, i)?);
            self.pending_self_callable = false;
        }

        let recursive = members.iter().any(|m| {
            m.upvalues
                .iter()
                .any(|uv| uv.is_local && group.contains(&(uv.index as usize)))
        });
        if !recursive {
            for member in &members {
                self.emit_make_closure(member);
            }
            return Ok(());
        }

        self.emit(Op::MakeRecClosures);
        self.emit_u8(checked_u8(n, "functions in a recursive group")?);
        for member in &members {
            self.emit_u16(member.proto_idx);
            self.emit_u8(member.n_captures);
            for uv in &member.upvalues {
                let index = uv.index as usize;
                if uv.is_local && group.contains(&index) {
                    self.emit_u8(REC_CAPTURE_GROUP);
                    self.emit_u16((index - first_slot) as u16);
                } else {
                    self.emit_u8(if uv.is_local {
                        REC_CAPTURE_LOCAL
                    } else {
                        REC_CAPTURE_UPVALUE
                    });
                    self.emit_u16(uv.index);
                }
            }
        }
        Ok(())
    }

    fn compile_clausal_fn_inner(
        &mut self,
        name: Option<&str>,
        arity: usize,
        arg_idx: usize,
        clauses: &[FunClause],
    ) -> Result<PendingClosure, CompileError> {
        let fn_name = if arg_idx == 0 {
            name.map(|s| s.to_string())
        } else {
            None
        };
        self.push_new_function(fn_name);
        self.add_local(format!("_arg{arg_idx}"));

        if arg_idx + 1 < arity {
            let inner = self.compile_clausal_fn_inner(None, arity, arg_idx + 1, clauses)?;
            self.emit_make_closure(&inner);
        } else {
            self.begin_scope();
            if arity == 1 {
                self.emit_get_var("_arg0")?;
                let scrut_slot = self.add_local("_scrut".to_string());
                let branches: Vec<_> = clauses.iter().map(|c| (&c.pats[0], &c.body)).collect();
                self.compile_case_branches_inner(scrut_slot, &branches, true)?;
            } else {
                for i in 0..arity {
                    self.emit_get_var(&format!("_arg{i}"))?;
                }
                self.emit_make_tuple(arity)?;
                let scrut_slot = self.add_local("_scrut".to_string());
                let tuple_pats: Vec<Pat> = clauses
                    .iter()
                    .map(|c| Pat {
                        kind: PatKind::Tuple(c.pats.clone()),
                        span: c.span,
                    })
                    .collect();
                let branches: Vec<_> = tuple_pats
                    .iter()
                    .zip(clauses.iter().map(|c| &c.body))
                    .collect();
                self.compile_case_branches_inner(scrut_slot, &branches, true)?;
            }
            self.end_scope_keep_result();
        }
        self.emit(Op::Return);
        self.finish_function_proto()
    }

    fn compile_curried_fn(
        &mut self,
        name: Option<&str>,
        pats: &[Pat],
        idx: usize,
        body: &Expr,
    ) -> Result<PendingClosure, CompileError> {
        let fn_name = if idx == 0 {
            name.map(|s| s.to_string())
        } else {
            None
        };
        self.push_new_function(fn_name);
        self.add_local(simple_pat_name(&pats[idx], &self.interner));
        if idx + 1 < pats.len() {
            let inner = self.compile_curried_fn(None, pats, idx + 1, body)?;
            self.emit_make_closure(&inner);
        } else {
            self.compile_expr_tail(body)?;
        }
        self.emit(Op::Return);
        self.finish_function_proto()
    }

    fn compile_lambda(&mut self, pat: &Pat, body: &Expr) -> Result<(), CompileError> {
        let closure = self.compile_lambda_proto(None, pat, body)?;
        self.emit_make_closure(&closure);
        Ok(())
    }

    fn compile_lambda_proto(
        &mut self,
        name: Option<String>,
        pat: &Pat,
        body: &Expr,
    ) -> Result<PendingClosure, CompileError> {
        self.push_new_function(name);
        if is_simple_pat(pat) {
            self.add_local(simple_pat_name(pat, &self.interner));
            self.compile_expr_tail(body)?;
        } else {
            self.add_local("_arg".to_string());
            self.begin_scope();
            self.emit_get_local(0);
            let scrut_slot = self.add_local("_scrut".to_string());
            self.compile_case_branches_inner(scrut_slot, &[(pat, body)], true)?;
            self.end_scope_keep_result();
        }
        self.emit(Op::Return);
        self.finish_function_proto()
    }

    fn finish_function(&mut self) -> Result<(), CompileError> {
        let closure = self.finish_function_proto()?;
        self.emit_make_closure(&closure);
        Ok(())
    }

    /// Pop the current function context and store its prototype. Its
    /// closure is created in the enclosing function by `emit_make_closure`
    /// or as part of a `MakeRecClosures` group.
    fn finish_function_proto(&mut self) -> Result<PendingClosure, CompileError> {
        let func_ctx = self.func_stack.pop().unwrap();
        let n_captures = checked_u8(func_ctx.upvalues.len(), "closure captures")?;
        let proto = FunctionProto {
            name: func_ctx.name,
            arity: func_ctx.arity,
            n_captures,
            n_locals: checked_u16(func_ctx.max_locals, "local slots")?,
            chunk: func_ctx.chunk,
        };
        let proto_idx = match func_ctx.reserved_proto {
            Some(idx) => {
                self.functions[idx as usize] = proto;
                idx
            }
            None => {
                let idx = checked_u16(self.functions.len(), "functions")?;
                self.functions.push(proto);
                idx
            }
        };
        Ok(PendingClosure {
            proto_idx,
            n_captures,
            upvalues: func_ctx.upvalues,
        })
    }

    fn emit_make_closure(&mut self, closure: &PendingClosure) {
        self.emit(Op::MakeClosure);
        self.emit_u16(closure.proto_idx);
        self.emit_u8(closure.n_captures);
        for uv in &closure.upvalues {
            self.emit_u8(if uv.is_local {
                REC_CAPTURE_LOCAL
            } else {
                REC_CAPTURE_UPVALUE
            });
            self.emit_u16(uv.index);
        }
    }

    // ── Case / Pattern Matching ──────────────────────────────────────
    //
    // Two-pass approach:
    //   Pass 1 (test): check all conditions, emit JumpIfFalse to shared fail
    //   Pass 2 (bind): if all tests pass, extract and bind variables
    // On failure, NO locals have been pushed, so NO cleanup is needed.

    fn compile_case_branches_inner(
        &mut self,
        scrut_slot: u16,
        branches: &[(&Pat, &Expr)],
        tail: bool,
    ) -> Result<(), CompileError> {
        let branches: Vec<_> = branches
            .iter()
            .map(|&(pat, body)| (vec![(scrut_slot, pat)], body))
            .collect();
        self.compile_multi_case_branches(&branches, tail)
    }

    /// Match each branch's patterns against their slots, all of them, and
    /// run the first branch that matches. With one pattern per branch this
    /// is a `case`; a flattened tuple parameter (see `flat_tuple_width`)
    /// matches one component per parameter slot.
    fn compile_multi_case_branches(
        &mut self,
        branches: &[(Vec<(u16, &Pat)>, &Expr)],
        tail: bool,
    ) -> Result<(), CompileError> {
        let mut end_jumps = Vec::new();

        for (parts, body) in branches {
            let locals_before = self.ctx().locals.len();
            let depth_before = self.ctx().scope_depth;
            self.begin_scope();

            let mut fail_jumps: Vec<(usize, usize)> = Vec::new(); // (jump_pos, locals_at_fail)
            for &(slot, pat) in parts {
                self.compile_pattern_test(slot, pat, &mut fail_jumps)?;
            }
            for &(slot, pat) in parts {
                self.compile_pattern_bind(slot, pat)?;
            }

            self.compile_expr_inner(body, tail)?;
            self.end_scope_keep_result();
            end_jumps.push(self.emit_jump(Op::Jump));

            // Fail path: each fail point has a different number of
            // temporaries on the stack. Emit a separate cleanup
            // trampoline for each, jumping to a shared landing pad. Fail
            // points without temporaries jump straight to the landing pad;
            // they must not fall into a later trampoline's pops.
            let mut landing_jumps = Vec::new();
            for &(fj, locals_at_fail) in &fail_jumps {
                let n_pops = locals_at_fail - locals_before;
                if n_pops == 0 {
                    landing_jumps.push(fj);
                    continue;
                }
                self.patch_jump(fj)?;
                for _ in 0..n_pops {
                    self.emit(Op::Pop);
                }
                landing_jumps.push(self.emit_jump(Op::Jump));
            }
            for j in landing_jumps {
                self.patch_jump(j)?;
            }

            // Restore compiler state for next branch
            let ctx = self.ctx_mut();
            ctx.locals.truncate(locals_before);
            ctx.scope_depth = depth_before;
        }

        // Non-exhaustive match: emit runtime panic
        let msg_idx = self.add_string_constant("non-exhaustive match")?;
        self.emit(Op::Panic);
        self.emit_u16(msg_idx);

        for j in end_jumps {
            self.patch_jump(j)?;
        }
        Ok(())
    }

    /// Pass 1: emit tests only. No locals are pushed.
    /// Each failed test emits JumpIfFalse into fail_jumps.
    fn compile_pattern_test(
        &mut self,
        slot: u16,
        pat: &Pat,
        fail_jumps: &mut Vec<(usize, usize)>,
    ) -> Result<(), CompileError> {
        match &pat.kind {
            PatKind::Wildcard | PatKind::Var(_) | PatKind::Unit => {} // always match

            PatKind::IntLit(n) => {
                self.emit_scalar_check(slot, Constant::Int(*n), fail_jumps)?;
            }
            PatKind::FloatLit(f) => {
                self.emit_scalar_check(slot, Constant::Float(*f), fail_jumps)?;
            }
            PatKind::WordLit(w) => {
                self.emit_scalar_check(slot, Constant::Word(*w), fail_jumps)?;
            }
            PatKind::BoolLit(b) => {
                // The scrutinee is already a bool: branch on it directly
                // (negated for `false`) instead of a generic Eq.
                self.emit_get_local(slot);
                if !*b {
                    self.emit(Op::Not);
                }
                let jmp = self.emit_jump(Op::JumpIfFalse);
                fail_jumps.push((jmp, self.ctx().locals.len()));
            }
            PatKind::StringLit(s) => {
                self.emit_scalar_check(slot, Constant::String(s.clone()), fail_jumps)?;
            }
            PatKind::CharLit(c) => {
                self.emit_scalar_check(slot, Constant::Char(*c), fail_jumps)?;
            }

            PatKind::Constructor(sym, payload) => {
                let name = self.interner.resolve(*sym).to_string();
                let tag = *self
                    .constructor_tags
                    .get(&name)
                    .ok_or_else(|| CompileError::codegen(format!("unknown constructor: {name}")))?;
                self.emit_tag_check(slot, tag, fail_jumps);
                if let Some(sub_pat) = payload {
                    // Need to test sub-pattern against field 0
                    // Push temp to get a slot, then pop after testing
                    self.emit_field_extract_test(slot, 0, sub_pat, fail_jumps)?;
                }
            }

            PatKind::Tuple(_) | PatKind::Record(_) => {
                for (i, p) in self.product_items(pat).into_iter().enumerate() {
                    self.emit_field_extract_test(slot, i, p, fail_jumps)?;
                }
            }

            PatKind::Cons(hd, tl) => {
                self.emit_tag_check(slot, 1, fail_jumps); // Cons = tag 1
                self.emit_field_extract_test(slot, 0, hd, fail_jumps)?;
                self.emit_field_extract_test(slot, 1, tl, fail_jumps)?;
            }

            PatKind::List(pats) => {
                assert!(
                    pats.is_empty(),
                    "non-empty list pattern should be desugared to Cons"
                );
                self.emit_tag_check(slot, 0, fail_jumps); // Nil = tag 0
            }

            PatKind::As(_, sub_pat) => {
                self.compile_pattern_test(slot, sub_pat, fail_jumps)?;
            }
            PatKind::Paren(p) | PatKind::Ann(p, _) => {
                self.compile_pattern_test(slot, p, fail_jumps)?;
            }
        }
        Ok(())
    }

    /// Helper: extract a field into a temp local, test sub-pattern, pop temp.
    fn emit_field_extract_test(
        &mut self,
        slot: u16,
        field_idx: usize,
        sub_pat: &Pat,
        fail_jumps: &mut Vec<(usize, usize)>,
    ) -> Result<(), CompileError> {
        if is_trivial_pat(sub_pat) {
            return Ok(()); // wildcard/var: nothing to test
        }
        // Push field value as temp local for sub-pattern testing
        let field_slot = self.emit_field_extract(slot, field_idx)?;
        self.compile_pattern_test(field_slot, sub_pat, fail_jumps)?;
        // Pop the temp local (we'll re-extract during bind phase)
        self.ctx_mut().locals.pop();
        self.emit(Op::Pop);
        Ok(())
    }

    /// Pass 2: bind pattern variables. All tests have passed.
    fn compile_pattern_bind(&mut self, slot: u16, pat: &Pat) -> Result<(), CompileError> {
        match &pat.kind {
            PatKind::Wildcard | PatKind::Unit => {}
            PatKind::Var(sym) => {
                let name = self.interner.resolve(*sym).to_string();
                self.emit_get_local(slot);
                self.add_local(name);
            }
            PatKind::IntLit(_)
            | PatKind::FloatLit(_)
            | PatKind::WordLit(_)
            | PatKind::BoolLit(_)
            | PatKind::StringLit(_)
            | PatKind::CharLit(_) => {} // no bindings

            PatKind::Constructor(_, None) => {}
            PatKind::Constructor(_, Some(sub_pat)) => {
                let field_slot = self.emit_field_extract(slot, 0)?;
                self.compile_pattern_bind(field_slot, sub_pat)?;
            }

            PatKind::Tuple(_) | PatKind::Record(_) => {
                for (i, p) in self.product_items(pat).into_iter().enumerate() {
                    let field_slot = self.emit_field_extract(slot, i)?;
                    self.compile_pattern_bind(field_slot, p)?;
                }
            }

            PatKind::Cons(hd, tl) => {
                let hd_slot = self.emit_field_extract(slot, 0)?;
                self.compile_pattern_bind(hd_slot, hd)?;
                let tl_slot = self.emit_field_extract(slot, 1)?;
                self.compile_pattern_bind(tl_slot, tl)?;
            }

            PatKind::List(_) => {} // empty list, nothing to bind

            PatKind::As(sym, sub_pat) => {
                let name = self.interner.resolve(*sym).to_string();
                self.emit_get_local(slot);
                self.add_local(name);
                self.compile_pattern_bind(slot, sub_pat)?;
            }
            PatKind::Paren(p) | PatKind::Ann(p, _) => self.compile_pattern_bind(slot, p)?,
        }
        Ok(())
    }

    // ── Generic binary op resolution ────────────────────────────────

    fn resolve_generic_binop(&self, op: BinOp, span: hiko_syntax::span::Span) -> Option<Op> {
        use hiko_types::ty::Type;
        let ty = self.infer_ctx.codegen.expr_types.get(&span)?;
        let is_int = matches!(ty, Type::Con(n) if n == "Int");
        let is_float = matches!(ty, Type::Con(n) if n == "Float");
        let is_word = matches!(ty, Type::Con(n) if n == "Word");
        match op {
            BinOp::Add if is_int => Some(Op::AddInt),
            BinOp::Add if is_float => Some(Op::AddFloat),
            BinOp::Add if is_word => Some(Op::AddWord),
            BinOp::Sub if is_int => Some(Op::SubInt),
            BinOp::Sub if is_float => Some(Op::SubFloat),
            BinOp::Sub if is_word => Some(Op::SubWord),
            BinOp::Mul if is_int => Some(Op::MulInt),
            BinOp::Mul if is_float => Some(Op::MulFloat),
            BinOp::Mul if is_word => Some(Op::MulWord),
            BinOp::Div if is_int => Some(Op::DivInt),
            BinOp::Div if is_float => Some(Op::DivFloat),
            BinOp::Div if is_word => Some(Op::DivWord),
            BinOp::Mod if is_int => Some(Op::ModInt),
            BinOp::Mod if is_word => Some(Op::ModWord),
            BinOp::Lt if is_int => Some(Op::LtInt),
            BinOp::Lt if is_float => Some(Op::LtFloat),
            BinOp::Lt if is_word => Some(Op::LtWord),
            BinOp::Gt if is_int => Some(Op::GtInt),
            BinOp::Gt if is_float => Some(Op::GtFloat),
            BinOp::Gt if is_word => Some(Op::GtWord),
            BinOp::Le if is_int => Some(Op::LeInt),
            BinOp::Le if is_float => Some(Op::LeFloat),
            BinOp::Le if is_word => Some(Op::LeWord),
            BinOp::Ge if is_int => Some(Op::GeInt),
            BinOp::Ge if is_float => Some(Op::GeFloat),
            BinOp::Ge if is_word => Some(Op::GeWord),
            _ => None,
        }
    }

    // ── Expressions ──────────────────────────────────────────────────

    /// Compiles a handle expression whose end is also the end of the current
    /// function, so the return clause is compiled in tail position.
    fn compile_handle(
        &mut self,
        body: &Expr,
        return_var: Symbol,
        return_body: &Expr,
        handlers: &[EffectHandler],
    ) -> Result<(), CompileError> {
        // A provider clause (every path ends in `resume k e`) becomes a
        // closure of (payload, k). `Perform` calls it at the perform site and
        // its result is the result of `perform`. The closures stay on the
        // stack as unnamed locals below the handler, which keeps them alive
        // while it is installed.
        self.begin_scope();
        let mut provider_slots = Vec::with_capacity(handlers.len());
        for handler in handlers {
            if ends_in_resume(&handler.body, handler.cont_var) {
                self.compile_provider_clause(handler)?;
                provider_slots.push(Some(self.add_local(String::new())));
            } else {
                provider_slots.push(None);
            }
        }

        // Emit InstallHandler: u16 n_clauses, then per clause:
        //   u16 effect_tag, u8 flags, u16 closure slot or i16 offset
        self.emit(Op::InstallHandler);
        let n_clauses = checked_u16(handlers.len(), "handler clauses")?;
        self.emit_u16(n_clauses);
        let mut clause_offset_positions = Vec::new();
        for (handler, provider_slot) in handlers.iter().zip(&provider_slots) {
            let eff_name = self.interner.resolve(handler.effect_name).to_string();
            let tag = *self
                .effect_tags
                .get(&eff_name)
                .ok_or_else(|| CompileError::codegen(format!("unknown effect: {eff_name}")))?;
            self.emit_u16(tag);
            match provider_slot {
                Some(slot) => {
                    self.emit_u8(HANDLER_CLAUSE_PROVIDER);
                    self.emit_u16(*slot);
                }
                None => {
                    self.emit_u8(0);
                    clause_offset_positions.push(self.chunk().code.len());
                    self.emit_u16(0); // placeholder offset
                }
            }
        }

        // Jump over clause code
        let skip_jump = self.emit_jump(Op::Jump);

        // An abort clause runs in this frame after `Perform` unwinds to the
        // handler. Its continuation slot holds Unit and cannot be read.
        let mut clause_end_jumps = Vec::new();
        let abort_clauses = handlers
            .iter()
            .zip(&provider_slots)
            .filter(|(_, slot)| slot.is_none());
        for ((handler, _), offset_pos) in abort_clauses.zip(clause_offset_positions) {
            self.patch_jump(offset_pos)?;
            self.begin_scope();
            let payload_name = self.interner.resolve(handler.payload_var).to_string();
            let cont_name = self.interner.resolve(handler.cont_var).to_string();
            self.add_local(payload_name);
            self.add_continuation_local(cont_name);
            self.compile_expr_inner(&handler.body, false)?;
            self.end_scope_keep_result();
            clause_end_jumps.push(self.emit_jump(Op::Jump));
        }

        // Patch skip_jump to land here (after clause code)
        self.patch_jump(skip_jump)?;

        // Compile the body (runs under the handler)
        self.compile_expr_inner(body, false)?;

        // Body returned normally; remove handler
        self.emit(Op::RemoveHandler);

        // Compile the return clause
        self.begin_scope();
        let return_var_name = self.interner.resolve(return_var).to_string();
        self.add_local(return_var_name);
        self.compile_expr_tail(return_body)?;
        self.end_scope_keep_result();

        // Patch all clause end jumps to here
        for j in clause_end_jumps {
            self.patch_jump(j)?;
        }
        self.end_scope_keep_result();
        Ok(())
    }

    /// Compile a provider clause as a closure taking the payload and a Unit
    /// continuation slot, and leave the closure on the stack.
    fn compile_provider_clause(&mut self, handler: &EffectHandler) -> Result<(), CompileError> {
        self.func_stack.push(FuncCtx::new(None, 2));
        let payload_name = self.interner.resolve(handler.payload_var).to_string();
        let cont_name = self.interner.resolve(handler.cont_var).to_string();
        self.add_local(payload_name);
        let cont_slot = self.add_continuation_local(cont_name);
        self.ctx_mut().provider_cont_slot = Some(cont_slot);
        self.compile_expr_tail(&handler.body)?;
        self.emit(Op::Return);
        self.finish_function()
    }

    fn compile_expr(&mut self, expr: &Expr) -> Result<(), CompileError> {
        self.compile_expr_inner(expr, false)
    }

    /// Compile operands left to right, leaving each value on the stack.
    ///
    /// Locals live on the same stack as operands, so while a later operand
    /// is compiled the earlier values occupy slots. Reserve those slots as
    /// unnamed locals; otherwise a `case` scrutinee, `let` binding or pattern
    /// temporary inside a later operand gets a slot index that ignores them.
    /// Whether `func` names the function being compiled, from its own body:
    /// a local recursive binding of one parameter, not shadowed by a local.
    fn is_self_call(&self, func: &Expr) -> bool {
        let ExprKind::Var(sym) = &func.kind else {
            return false;
        };
        let ctx = self.ctx();
        if !ctx.self_callable || ctx.arity != 1 {
            return false;
        }
        let name = self.interner.resolve(*sym);
        ctx.name.as_deref() == Some(name) && !ctx.locals.iter().any(|local| local.name == name)
    }

    /// The flat proto and tuple components of `func arg`, when `func` names
    /// a function with a tuple flat entry and `arg` is a tuple expression.
    /// Or, when `func arg` is `f a1 ... aN` supplying every argument of a
    /// curried function with a flat entry, the flat proto and `a1 ... aN`.
    fn flat_call_target<'e>(
        &mut self,
        func: &'e Expr,
        arg: &'e Expr,
    ) -> Option<(u16, Vec<&'e Expr>)> {
        if let ExprKind::Var(sym) = &strip_parens(func).kind
            && let ExprKind::Tuple(items) = &strip_parens(arg).kind
        {
            let name = self.interner.resolve(*sym).to_string();
            let flat = self.direct_flat_proto(&name, items.len(), FlatShape::Tuple)?;
            return Some((flat, items.iter().collect()));
        }
        // Count the spine and check the head before allocating: most
        // applications are not saturated calls of a known curried function.
        let mut width = 1;
        let mut head = strip_parens(func);
        while let ExprKind::App(f, _) = &head.kind {
            width += 1;
            head = strip_parens(f);
        }
        let ExprKind::Var(sym) = &head.kind else {
            return None;
        };
        if width < 2 {
            return None;
        }
        let name = self.interner.resolve(*sym).to_string();
        let flat = self.direct_flat_proto(&name, width, FlatShape::Curried)?;
        let mut args = Vec::with_capacity(width);
        args.push(arg);
        let mut head = strip_parens(func);
        while let ExprKind::App(f, a) = &head.kind {
            args.push(a);
            head = strip_parens(f);
        }
        args.reverse();
        Some((flat, args))
    }

    fn compile_operands(&mut self, operands: &[&Expr]) -> Result<(), CompileError> {
        let locals_before = self.ctx().locals.len();
        for (i, operand) in operands.iter().enumerate() {
            self.compile_expr(operand)?;
            if i + 1 < operands.len() {
                // An empty name never resolves as a variable.
                self.add_local(String::new());
            }
        }
        self.ctx_mut().locals.truncate(locals_before);
        Ok(())
    }

    fn compile_record(&mut self, fields: &[RecordField<Expr>]) -> Result<(), CompileError> {
        let order = record_order(fields, &self.interner);
        if order.iter().copied().eq(0..fields.len()) {
            let operands: Vec<_> = fields.iter().map(|f| &f.value).collect();
            self.compile_operands(&operands)?;
            return self.emit_make_tuple(fields.len());
        }

        // A later initializer may allocate, suspend, or introduce locals.
        // Keep earlier values in unnamed, stack-rooted slots until assembly.
        self.begin_scope();
        let base = self.ctx().locals.len();
        for field in fields {
            self.compile_expr(&field.value)?;
            self.add_local(String::new());
        }
        for index in order {
            self.emit_get_local(checked_u16(base + index, "record field temporaries")?);
        }
        self.emit_make_tuple(fields.len())?;
        self.end_scope_keep_result();
        Ok(())
    }

    fn compile_expr_tail(&mut self, expr: &Expr) -> Result<(), CompileError> {
        self.compile_expr_inner(expr, true)
    }

    fn compile_expr_inner(&mut self, expr: &Expr, tail: bool) -> Result<(), CompileError> {
        self.emit_span(expr.span);
        match &expr.kind {
            ExprKind::IntLit(n) => self.emit_constant(Constant::Int(*n))?,
            ExprKind::FloatLit(f) => self.emit_constant(Constant::Float(*f))?,
            ExprKind::WordLit(w) => self.emit_constant(Constant::Word(*w))?,
            ExprKind::StringLit(s) => self.emit_constant(Constant::String(s.clone()))?,
            ExprKind::CharLit(c) => self.emit_constant(Constant::Char(*c))?,
            ExprKind::BoolLit(true) => self.emit(Op::True),
            ExprKind::BoolLit(false) => self.emit(Op::False),
            ExprKind::Unit => self.emit(Op::Unit),
            ExprKind::Var(sym) | ExprKind::Constructor(sym) => {
                let name = self.interner.resolve(*sym).to_string();
                if self.is_continuation(&name) {
                    return Err(continuation_error(
                        expr.span,
                        format!(
                            "the continuation `{name}` is not a value; use it only as \
                             `resume {name} e` at the end of a handler clause"
                        ),
                    ));
                }
                self.emit_get_var(&name)?;
            }

            ExprKind::Record(fields) => self.compile_record(fields)?,
            ExprKind::Project(receiver, ..) => {
                let slot = *self
                    .infer_ctx
                    .codegen
                    .projection_slots
                    .get(&expr.span)
                    .ok_or_else(|| CompileError::codegen("missing typed record projection"))?;
                if let Some(local) = self.local_var(receiver) {
                    self.emit_local_field(local, slot)?;
                } else {
                    self.compile_expr(receiver)?;
                    self.emit_span(expr.span);
                    self.emit_get_field(slot)?;
                }
            }
            ExprKind::Tuple(elems) => {
                let elems_refs: Vec<&Expr> = elems.iter().collect();
                self.compile_operands(&elems_refs)?;
                self.emit_make_tuple(elems.len())?;
            }
            ExprKind::List(elems) => {
                // Same code as the nested `e1 :: (e2 :: ... :: [])`: the
                // elements left to right, then Nil, then one MakeCons each.
                let locals_before = self.ctx().locals.len();
                for elem in elems {
                    self.compile_expr(elem)?;
                    // An empty name never resolves as a variable.
                    self.add_local(String::new());
                }
                self.ctx_mut().locals.truncate(locals_before);
                self.emit(Op::MakeData);
                self.emit_u16(0); // Nil
                self.emit_u8(0);
                for _ in elems {
                    self.emit(Op::MakeCons);
                }
            }
            ExprKind::Cons(head, tail) => {
                self.compile_operands(&[head, tail])?;
                self.emit(Op::MakeCons);
            }

            ExprKind::BinOp(BinOp::Andalso | BinOp::Orelse, _, _) => {
                unreachable!("desugared to if-then-else")
            }
            ExprKind::BinOp(op, lhs, rhs) => {
                let resolved_op = self
                    .resolve_generic_binop(*op, expr.span)
                    .unwrap_or_else(|| binop_to_op(*op));
                self.compile_operands(&[lhs, rhs])?;
                self.emit(resolved_op);
            }

            ExprKind::UnaryNeg(e) => {
                self.compile_expr(e)?;
                let is_float = self
                    .infer_ctx
                    .codegen
                    .expr_types
                    .get(&expr.span)
                    .is_some_and(|t| matches!(t, hiko_types::ty::Type::Con(n) if n == "Float"));
                self.emit(if is_float { Op::NegFloat } else { Op::Neg });
            }
            ExprKind::Not(_) => {
                unreachable!("desugared to if-then-else")
            }
            ExprKind::Template { .. } => unreachable!("desugared to its lowered form"),

            ExprKind::App(func, arg) if self.is_self_call(func) => {
                // A local recursive function calling itself: same function,
                // same captures, so no closure is looked up.
                self.compile_expr(arg)?;
                // The call op carries the call's span, not its last argument's.
                self.emit_span(expr.span);
                self.emit(if tail { Op::TailCallSelf } else { Op::CallSelf });
            }
            ExprKind::App(func, arg)
                if let Some((flat, args)) = self.flat_call_target(func, arg) =>
            {
                // `f (e1, ..., eN)` of a function with a flat entry: pass the
                // components as arguments instead of building a tuple.
                // `f a1 ... aN` supplying every argument of a curried
                // function: skip the intermediate closures. Their creation
                // has no effect, and arguments still evaluate left to right.
                self.compile_operands(&args)?;
                self.emit_span(expr.span);
                self.emit(if tail {
                    Op::TailCallDirect
                } else {
                    Op::CallDirect
                });
                self.emit_u16(flat);
            }
            ExprKind::App(func, arg) => {
                // Check for direct call: App(Var(name), arg) where name
                // is a known global function with no captures
                let direct_proto = if let ExprKind::Var(sym) = &func.kind {
                    let name = self.interner.resolve(*sym).to_string();
                    self.direct_call_proto(&name)
                } else {
                    None
                };
                if let Some(proto_idx) = direct_proto {
                    self.compile_expr(arg)?;
                    self.emit_span(expr.span);
                    if tail {
                        self.emit(Op::TailCallDirect);
                    } else {
                        self.emit(Op::CallDirect);
                    }
                    self.emit_u16(proto_idx);
                } else {
                    self.compile_operands(&[func, arg])?;
                    self.emit_span(expr.span);
                    if tail {
                        self.emit(Op::TailCall);
                    } else {
                        self.emit(Op::Call);
                    }
                    self.emit_u8(1);
                }
            }

            ExprKind::Fn(pat, body) => self.compile_lambda(pat, body)?,

            ExprKind::If(cond, then_br, else_br) => {
                let else_jump = self.compile_cond_jump(cond)?;
                self.compile_expr_inner(then_br, tail)?;
                let end_jump = self.emit_jump(Op::Jump);
                self.patch_jump(else_jump)?;
                self.compile_expr_inner(else_br, tail)?;
                self.patch_jump(end_jump)?;
            }

            ExprKind::Let(decls, body) => {
                self.begin_scope();
                for d in decls {
                    self.compile_decl(d)?;
                }
                self.compile_expr_inner(body, tail)?;
                self.end_scope_keep_result();
            }

            ExprKind::Case(scrutinee, branches) => {
                self.begin_scope();
                self.compile_expr(scrutinee)?;
                let scrut_slot = self.add_local("_scrut".to_string());
                let branch_refs: Vec<_> = branches.iter().map(|(p, e)| (p, e)).collect();
                self.compile_case_branches_inner(scrut_slot, &branch_refs, tail)?;
                self.end_scope_keep_result();
            }

            ExprKind::Ann(e, _) | ExprKind::Paren(e) => self.compile_expr_inner(e, tail)?,

            ExprKind::Perform(sym, arg) => {
                let name = self.interner.resolve(*sym).to_string();
                let tag = *self
                    .effect_tags
                    .get(&name)
                    .ok_or_else(|| CompileError::codegen(format!("unknown effect: {name}")))?;
                self.compile_expr_inner(arg, false)?;
                self.emit(Op::Perform);
                self.emit_u16(tag);
            }

            ExprKind::Handle {
                body,
                return_var,
                return_body,
                handlers,
            } => self.compile_handle(body, *return_var, return_body, handlers)?,

            ExprKind::Resume(cont, arg) => {
                // In a provider clause, `resume k e` in tail position is the
                // clause's result: `Perform` returns it to the perform site.
                let resumes_this_clause = tail
                    && match &strip_parens(cont).kind {
                        ExprKind::Var(sym) => {
                            let name = self.interner.resolve(*sym).to_string();
                            self.resolve_local(&name)
                                .is_some_and(|slot| self.ctx().provider_cont_slot == Some(slot))
                        }
                        _ => false,
                    };
                if !resumes_this_clause {
                    return Err(continuation_error(
                        expr.span,
                        "`resume k e` is supported only at the end of a handler clause, \
                         with every path of the clause ending in `resume k e`",
                    ));
                }
                self.compile_expr_inner(arg, false)?;
            }
        }
        Ok(())
    }
}

/// Convert a count or index to a `u8` bytecode operand, failing instead of
/// silently truncating.
fn checked_u8(value: usize, what: &str) -> Result<u8, CompileError> {
    u8::try_from(value).map_err(|_| {
        CompileError::codegen(format!(
            "too many {what}: {value} exceeds the bytecode limit of {}",
            u8::MAX
        ))
    })
}

/// Convert a count or index to a `u16` bytecode operand, failing instead of
/// silently truncating.
fn checked_u16(value: usize, what: &str) -> Result<u16, CompileError> {
    u16::try_from(value).map_err(|_| {
        CompileError::codegen(format!(
            "too many {what}: {value} exceeds the bytecode limit of {}",
            u16::MAX
        ))
    })
}

/// A misuse of a handler clause's continuation, reported at its source
/// location.
fn continuation_error(span: Span, message: impl Into<String>) -> CompileError {
    CompileError::Type(TypeError {
        message: message.into(),
        span,
    })
}

fn strip_pat_parens(pat: &Pat) -> &Pat {
    match &pat.kind {
        PatKind::Paren(p) | PatKind::Ann(p, _) => strip_pat_parens(p),
        _ => pat,
    }
}

fn strip_parens(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Paren(e) | ExprKind::Ann(e, _) => strip_parens(e),
        _ => expr,
    }
}

/// Whether every path through a clause body ends in `resume k e`, which
/// makes the clause a provider. Shadowing is checked when `resume` is
/// compiled.
fn ends_in_resume(expr: &Expr, cont: Symbol) -> bool {
    match &strip_parens(expr).kind {
        ExprKind::Resume(k, _) => matches!(strip_parens(k).kind, ExprKind::Var(sym) if sym == cont),
        ExprKind::Let(_, body) => ends_in_resume(body, cont),
        ExprKind::If(_, then_branch, else_branch) => {
            ends_in_resume(then_branch, cont) && ends_in_resume(else_branch, cont)
        }
        ExprKind::Case(_, branches) => {
            !branches.is_empty() && branches.iter().all(|(_, body)| ends_in_resume(body, cont))
        }
        _ => false,
    }
}

fn simple_pat_name(pat: &Pat, interner: &StringInterner) -> String {
    match &pat.kind {
        PatKind::Var(sym) => interner.resolve(*sym).to_string(),
        PatKind::Wildcard => "_".to_string(),
        PatKind::Paren(p) | PatKind::Ann(p, _) => simple_pat_name(p, interner),
        _ => "_".to_string(),
    }
}

/// The components of a tuple pattern, under any parentheses and type
/// annotations.
fn tuple_components(pat: &Pat) -> Option<&[Pat]> {
    match &pat.kind {
        PatKind::Tuple(items) => Some(items),
        PatKind::Paren(p) | PatKind::Ann(p, _) => tuple_components(p),
        _ => None,
    }
}

/// N when every clause of `binding` takes one tuple pattern of N >= 2
/// components, so the function can take the components as N arguments.
fn flat_tuple_width(binding: &FunBinding) -> Option<usize> {
    let mut width = None;
    for clause in &binding.clauses {
        let [pat] = clause.pats.as_slice() else {
            return None;
        };
        let n = tuple_components(pat)?.len();
        if n < 2 || n > usize::from(u8::MAX) || width.is_some_and(|w| w != n) {
            return None;
        }
        width = Some(n);
    }
    width
}

/// A top-level function compiles into its reserved proto and captures
/// nothing, which the direct calls emitted inside its group rely on.
fn check_top_level_closure(
    name: &str,
    closure: &PendingClosure,
    reserved: u16,
) -> Result<(), CompileError> {
    if closure.proto_idx != reserved || closure.n_captures != 0 {
        return Err(CompileError::codegen(format!(
            "top-level function `{name}` was compiled with captures"
        )));
    }
    Ok(())
}

/// The one clause of a function that `compile_fun_binding` compiles as
/// nested one-argument closures: every parameter is simple.
fn simple_clause(binding: &FunBinding) -> Option<&FunClause> {
    let [clause] = binding.clauses.as_slice() else {
        return None;
    };
    clause.pats.iter().all(is_simple_pat).then_some(clause)
}

/// The width and shape of a function's flat entry, if it gets one: a tuple
/// parameter, or a curried function of at least two parameters.
fn flat_shape(binding: &FunBinding) -> Option<(usize, FlatShape)> {
    if let Some(width) = flat_tuple_width(binding) {
        return Some((width, FlatShape::Tuple));
    }
    let width = simple_clause(binding)?.pats.len();
    (width >= 2 && width <= usize::from(u8::MAX)).then_some((width, FlatShape::Curried))
}

fn is_simple_pat(pat: &Pat) -> bool {
    match &pat.kind {
        PatKind::Var(_) | PatKind::Wildcard => true,
        PatKind::Paren(p) | PatKind::Ann(p, _) => is_simple_pat(p),
        _ => false,
    }
}

fn is_trivial_pat(pat: &Pat) -> bool {
    match &pat.kind {
        PatKind::Var(_) | PatKind::Wildcard | PatKind::Unit => true,
        PatKind::Paren(p) | PatKind::Ann(p, _) => is_trivial_pat(p),
        _ => false,
    }
}

fn binop_to_op(op: BinOp) -> Op {
    match op {
        BinOp::Pipe => unreachable!("pipeline is desugared to application"),
        // Int-specific
        BinOp::AddInt => Op::AddInt,
        BinOp::SubInt => Op::SubInt,
        BinOp::MulInt => Op::MulInt,
        BinOp::DivInt => Op::DivInt,
        BinOp::ModInt => Op::ModInt,
        BinOp::LtInt => Op::LtInt,
        BinOp::GtInt => Op::GtInt,
        BinOp::LeInt => Op::LeInt,
        BinOp::GeInt => Op::GeInt,
        // Word-specific
        BinOp::AddWord => Op::AddWord,
        BinOp::SubWord => Op::SubWord,
        BinOp::MulWord => Op::MulWord,
        BinOp::DivWord => Op::DivWord,
        BinOp::ModWord => Op::ModWord,
        BinOp::LtWord => Op::LtWord,
        BinOp::GtWord => Op::GtWord,
        BinOp::LeWord => Op::LeWord,
        BinOp::GeWord => Op::GeWord,
        // String
        BinOp::ConcatStr => Op::ConcatString,
        // Equality
        BinOp::Eq => Op::Eq,
        BinOp::Ne => Op::Ne,
        // Short-circuit
        BinOp::Andalso | BinOp::Orelse => unreachable!("short-circuit ops handled separately"),
        // Generic ops should be resolved via expr_types in resolve_generic_binop
        BinOp::Add
        | BinOp::Sub
        | BinOp::Mul
        | BinOp::Div
        | BinOp::Mod
        | BinOp::Lt
        | BinOp::Gt
        | BinOp::Le
        | BinOp::Ge => {
            unreachable!("generic ops should be resolved via expr_types")
        }
    }
}

#[cfg(test)]
mod tests;
