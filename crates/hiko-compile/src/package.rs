//! Package ownership, dependency authorization and source resolution.
//!
//! Definitions arrive from the operator's metadata or linked extensions;
//! imported source never supplies its own identity or permissions.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(feature = "loader-integrity-blake3")]
use crate::compiler::module_cache_path;
#[cfg(any(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
use crate::compiler::verify_blake3;
use crate::compiler::{CompileError, checked_builtin_module, normalize_blake3};

/// Provenance, independent of a module's cache path or contents.
/// Possessing an identity does not grant compiler-owned builtin authority.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PackageOwner(Arc<OwnerIdentity>);

#[derive(Debug, PartialEq, Eq, Hash)]
enum OwnerIdentity {
    Project(PathBuf),
    Locked {
        name: String,
        version: String,
        base_url: String,
    },
    Extension {
        provider: String,
        package: String,
    },
    EmbeddedProject,
    Builtin,
}

impl PackageOwner {
    /// A local package rooted at an existing canonical directory.
    pub fn project(root: &Path) -> Result<Self, CompileError> {
        let root = std::fs::canonicalize(root).map_err(|e| {
            CompileError::codegen(format!(
                "cannot resolve package root '{}': {e}",
                root.display()
            ))
        })?;
        if !root.is_dir() {
            return Err(CompileError::codegen(format!(
                "package root '{}' is not a directory",
                root.display()
            )));
        }
        Ok(Self::project_root(root))
    }

    pub(crate) fn project_root(root: PathBuf) -> Self {
        Self(Arc::new(OwnerIdentity::Project(root)))
    }

    /// Identity from a validated lock entry. The catalog validates definitions,
    /// including reserved names, before permitting any resolution.
    pub fn locked(name: &str, version: &str, base_url: &str) -> Self {
        Self(Arc::new(OwnerIdentity::Locked {
            name: name.into(),
            version: version.into(),
            base_url: base_url.into(),
        }))
    }

    pub fn extension(provider: &str, package: &str) -> Self {
        Self(Arc::new(OwnerIdentity::Extension {
            provider: provider.into(),
            package: package.into(),
        }))
    }

    pub(crate) fn embedded_project() -> Self {
        Self(Arc::new(OwnerIdentity::EmbeddedProject))
    }

    /// Locked provenance, retained unchanged when a module is sealed.
    pub fn locked_identity(&self) -> Option<(&str, &str, &str)> {
        match self.0.as_ref() {
            OwnerIdentity::Locked {
                name,
                version,
                base_url,
            } => Some((name, version, base_url)),
            _ => None,
        }
    }

    pub(crate) fn builtin() -> Self {
        Self(Arc::new(OwnerIdentity::Builtin))
    }

    pub(crate) fn is_builtin(&self) -> bool {
        matches!(self.0.as_ref(), OwnerIdentity::Builtin)
    }

    pub fn name(&self) -> &str {
        match self.0.as_ref() {
            OwnerIdentity::Project(_) | OwnerIdentity::EmbeddedProject => "Proj",
            OwnerIdentity::Locked { name, .. } => name,
            OwnerIdentity::Extension { package, .. } => package,
            OwnerIdentity::Builtin => "__Builtin",
        }
    }

    /// The canonical root whose `src/` holds a project owner's `Proj` modules.
    pub(crate) fn project_source_root(&self) -> Option<&Path> {
        match self.0.as_ref() {
            OwnerIdentity::Project(root) => Some(root),
            _ => None,
        }
    }

    /// The package namespace `Proj` selects for a non-project owner, if any.
    pub(crate) fn owned_package_name(&self) -> Option<&str> {
        match self.0.as_ref() {
            OwnerIdentity::Locked { name, .. } => Some(name),
            OwnerIdentity::Extension { package, .. } => Some(package),
            OwnerIdentity::Project(_) | OwnerIdentity::EmbeddedProject | OwnerIdentity::Builtin => {
                None
            }
        }
    }

    /// Shared authorization for the catalog and live compiler adapters.
    /// Installing a package in the consumer never grants its peers access.
    pub(crate) fn check_dependency<'a>(
        &self,
        import: &str,
        dependencies: impl IntoIterator<Item = &'a str>,
    ) -> Result<(), CompileError> {
        let (package, _) = import_path(import)?;
        if package == "Proj"
            || package == self.name()
            || dependencies.into_iter().any(|name| name == package)
        {
            Ok(())
        } else {
            Err(denied(self, import, package))
        }
    }

    pub(crate) fn is_embedded_project(&self) -> bool {
        matches!(self.0.as_ref(), OwnerIdentity::EmbeddedProject)
    }
}

/// Logical identity shared by an owner's qualified and Proj imports.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ModuleIdentity {
    owner: PackageOwner,
    module: String,
}

impl ModuleIdentity {
    pub fn owner(&self) -> &PackageOwner {
        &self.owner
    }
    pub fn module(&self) -> &str {
        &self.module
    }
}

/// Installed bytes are located explicitly; one origin never falls back to another.
#[derive(Debug)]
pub enum PinnedSource {
    /// Package root containing modules/.
    Local(PathBuf),
    /// Installed cache, using the existing URL/hash cache key.
    Cache(PathBuf),
    /// Module-relative name to source bytes, supplied by the sealed artifact.
    Embedded(BTreeMap<String, String>),
}

#[derive(Debug)]
pub enum ModuleSources {
    /// Mutable source under the project owner's src/.
    Project,
    Pinned {
        hashes: BTreeMap<String, String>,
        source: PinnedSource,
    },
    /// Linked host source; exact library imports retain ExtensionRequires semantics.
    Extension {
        modules: BTreeMap<String, String>,
        requires: BTreeSet<String>,
    },
}

/// Input from the reviewed catalog, never from a module being compiled.
/// Dependencies name installed packages/extensions, not version constraints.
#[derive(Debug)]
pub struct PackageDefinition {
    pub owner: PackageOwner,
    pub dependencies: BTreeSet<String>,
    pub sources: ModuleSources,
}

/// One validated namespace, with per-owner dependency authority.
#[derive(Debug)]
pub struct ModuleCatalog {
    owners: HashMap<PackageOwner, PackageDefinition>,
    names: BTreeMap<String, PackageOwner>,
}

impl ModuleCatalog {
    pub fn new(definitions: Vec<PackageDefinition>) -> Result<Self, CompileError> {
        let mut catalog = Self {
            owners: HashMap::new(),
            names: BTreeMap::new(),
        };
        for mut definition in definitions {
            let owner = &definition.owner;
            match (owner.0.as_ref(), &mut definition.sources) {
                (OwnerIdentity::Project(_), ModuleSources::Project) => {}
                (
                    OwnerIdentity::Project(_),
                    ModuleSources::Pinned {
                        source: PinnedSource::Embedded(_),
                        ..
                    },
                )
                | (OwnerIdentity::Locked { .. }, ModuleSources::Pinned { .. })
                | (OwnerIdentity::Extension { .. }, ModuleSources::Extension { .. }) => {}
                _ => {
                    return Err(CompileError::codegen(format!(
                        "invalid source kind for package {:?}",
                        owner
                    )));
                }
            }
            if !matches!(owner.0.as_ref(), OwnerIdentity::Project(_)) {
                validate_package_name(owner.name())?;
            }
            if let OwnerIdentity::Locked {
                version, base_url, ..
            } = owner.0.as_ref()
                && (version.is_empty() || base_url.is_empty())
            {
                return Err(CompileError::codegen(format!(
                    "package {} needs a locked version and base URL",
                    owner.name()
                )));
            }
            if let ModuleSources::Pinned { hashes, source } = &mut definition.sources {
                for (module, hash) in hashes.iter_mut() {
                    module_file(module)?;
                    *hash = normalized_hash(hash)?;
                }
                if let PinnedSource::Embedded(modules) = source
                    && !modules.keys().eq(hashes.keys())
                {
                    return Err(CompileError::codegen(format!(
                        "embedded package {} must contain exactly its pinned modules",
                        owner.name()
                    )));
                }
            }
            if let ModuleSources::Extension { modules, requires } = &definition.sources {
                for module in modules.keys() {
                    module_file(module)?;
                }
                for import in requires {
                    let package = extension_requirement(import)?;
                    if package != owner.name() && !definition.dependencies.contains(package) {
                        return Err(denied(owner, import, package));
                    }
                }
            }
            if let Some(previous) = catalog.names.insert(owner.name().into(), owner.clone()) {
                return Err(CompileError::codegen(format!(
                    "package name {} collides between {:?} and {:?}",
                    owner.name(),
                    previous,
                    owner
                )));
            }
            catalog.owners.insert(owner.clone(), definition);
        }
        for owner in catalog.names.values() {
            let definition = &catalog.owners[owner];
            for dependency in &definition.dependencies {
                validate_package_name(dependency)?;
                if !catalog.names.contains_key(dependency) {
                    return Err(CompileError::codegen(format!(
                        "package {} declares unavailable dependency {dependency}; declare and install it in hiko.toml or provide its extension",
                        definition.owner.name()
                    )));
                }
            }
        }
        Ok(catalog)
    }

    /// A bundle supplies bytes only. The project still chooses the owner,
    /// authorizes the import and provides every pin and dependency edge.
    #[cfg(feature = "loader-integrity-blake3")]
    pub(crate) fn bundled_source(
        &self,
        owner: &PackageOwner,
        import: &str,
        dependencies: &[String],
        pins: &HashMap<String, String>,
    ) -> Result<Option<String>, CompileError> {
        let Some(package) = self.owners.get(owner) else {
            return Ok(None);
        };
        let ModuleSources::Pinned {
            hashes,
            source: PinnedSource::Embedded(_),
        } = &package.sources
        else {
            return Err(CompileError::codegen(format!(
                "expected embedded sources for {import}"
            )));
        };
        if package.dependencies != dependencies.iter().cloned().collect()
            || hashes.len() != pins.len()
            || pins.iter().any(|(name, hash)| {
                hashes.get(name) != Some(&crate::compiler::normalize_blake3(hash))
            })
        {
            return Err(CompileError::codegen(format!(
                "locked pins or dependencies differ from bundled package {}; use the matching lock or rebuild the distribution",
                owner.name()
            )));
        }
        // Authority has already been checked by the live compiler. Resolve
        // only within this exact owner, not through the bundle's other edges.
        Ok(Some(
            self.resolve(Some(owner), import)?
                .read_source()?
                .into_owned(),
        ))
    }

    /// Resolve relative to the supplied source owner, never the consuming project.
    /// The caller keeps this identity with inferred and compiled source.
    pub fn resolve(
        &self,
        owner: Option<&PackageOwner>,
        import: &str,
    ) -> Result<ResolvedModule<'_>, CompileError> {
        let (package, module) = import_path(import)?;
        if package == "__Builtin" {
            let builtin = checked_builtin_module(
                import,
                module,
                owner,
                owner.map_or("entry module", PackageOwner::name),
                false,
            )?;
            return Ok(ResolvedModule {
                identity: ModuleIdentity {
                    owner: PackageOwner::builtin(),
                    module: module.into(),
                },
                target: ModuleTarget::Text {
                    source: builtin.source,
                    hash: None,
                },
            });
        }
        let owner = owner.ok_or_else(|| missing_project(import))?;
        let importer = self.owners.get(owner).ok_or_else(|| {
            CompileError::codegen(format!(
                "importing package {:?} is not in this catalog",
                owner
            ))
        })?;
        let target = if package == "Proj" {
            owner
        } else {
            self.names
                .get(package)
                .ok_or_else(|| denied(owner, import, package))?
        };
        owner.check_dependency(import, importer.dependencies.iter().map(String::as_str))?;
        let definition = &self.owners[target];
        if target != owner && !matches!(definition.sources, ModuleSources::Extension { .. }) {
            check_requires(importer, import)?;
        }
        let identity = ModuleIdentity {
            owner: target.clone(),
            module: module.into(),
        };
        let missing = |expected: String| {
            CompileError::codegen(format!(
                "module {import} is missing from package {}: expected {expected}",
                target.name()
            ))
        };
        let target = match &definition.sources {
            ModuleSources::Project => {
                let OwnerIdentity::Project(root) = definition.owner.0.as_ref() else {
                    unreachable!("catalog source kind was validated");
                };
                project_module_file(root, module, import, target.name())?;
                ModuleTarget::Local {
                    root,
                    relative: Path::new("src").join(module_file(module)?),
                    hash: None,
                }
            }
            ModuleSources::Pinned { hashes, source } => {
                let hash = hashes
                    .get(module)
                    .ok_or_else(|| missing(format!("locked module {module}")))?;
                match source {
                    PinnedSource::Local(root) => {
                        let relative = Path::new("modules").join(module_file(module)?);
                        checked_module_file(root, &relative, import, target.name())?;
                        ModuleTarget::Local {
                            root,
                            relative,
                            hash: Some(hash),
                        }
                    }
                    PinnedSource::Cache(directory) => {
                        #[cfg(feature = "loader-integrity-blake3")]
                        {
                            let OwnerIdentity::Locked { base_url, .. } = target.0.as_ref() else {
                                unreachable!("only locked packages use a cache");
                            };
                            let relative =
                                module_file(module)?.to_string_lossy().replace('\\', "/");
                            let url =
                                format!("{}/modules/{relative}", base_url.trim_end_matches('/'));
                            ModuleTarget::File {
                                path: module_cache_path(directory, &url, hash),
                                hash: Some(hash),
                            }
                        }
                        #[cfg(not(feature = "loader-integrity-blake3"))]
                        {
                            let _ = directory;
                            return Err(CompileError::codegen(
                                "cached packages require cargo feature 'loader-integrity-blake3'",
                            ));
                        }
                    }
                    PinnedSource::Embedded(modules) => ModuleTarget::Text {
                        source: modules
                            .get(module)
                            .ok_or_else(|| missing(format!("embedded module {module}")))?,
                        hash: Some(hash),
                    },
                }
            }
            ModuleSources::Extension { modules, .. } => ModuleTarget::Text {
                source: modules
                    .get(module)
                    .ok_or_else(|| missing(format!("extension module {module}")))?,
                hash: None,
            },
        };
        Ok(ResolvedModule { identity, target })
    }
}

#[derive(Debug)]
enum ModuleTarget<'a> {
    Local {
        root: &'a Path,
        relative: PathBuf,
        hash: Option<&'a str>,
    },
    #[cfg(feature = "loader-integrity-blake3")]
    File {
        path: PathBuf,
        hash: Option<&'a str>,
    },
    Text {
        source: &'a str,
        hash: Option<&'a str>,
    },
}

/// A resolution with immutable owner provenance. Reading never writes or fetches.
#[derive(Debug)]
pub struct ResolvedModule<'a> {
    identity: ModuleIdentity,
    target: ModuleTarget<'a>,
}

impl ResolvedModule<'_> {
    pub fn identity(&self) -> &ModuleIdentity {
        &self.identity
    }

    pub fn read_source(&self) -> Result<Cow<'_, str>, CompileError> {
        let (source, hash) = match &self.target {
            ModuleTarget::Local {
                root,
                relative,
                hash,
            } => {
                let import = format!("{}.{}", self.identity.owner.name(), self.identity.module);
                let path =
                    checked_module_file(root, relative, &import, self.identity.owner.name())?;
                let source = std::fs::read_to_string(&path).map_err(|e| {
                    CompileError::codegen(format!(
                        "cannot read module {import} at '{}': {e}",
                        path.display()
                    ))
                })?;
                (Cow::Owned(source), *hash)
            }
            #[cfg(feature = "loader-integrity-blake3")]
            ModuleTarget::File { path, hash } => {
                let source = std::fs::read_to_string(path).map_err(|e| {
                    CompileError::codegen(format!(
                        "cannot read module {}.{} at '{}': {e}; run 'hiko install' for locked sources",
                        self.identity.owner.name(), self.identity.module, path.display()
                    ))
                })?;
                (Cow::Owned(source), *hash)
            }
            ModuleTarget::Text { source, hash } => (Cow::Borrowed(*source), *hash),
        };
        if let Some(hash) = hash {
            #[cfg(any(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
            verify_blake3(
                source.as_bytes(),
                hash,
                &format!(
                    "module {}.{}",
                    self.identity.owner.name(),
                    self.identity.module
                ),
            )?;
            #[cfg(not(any(feature = "loader-integrity-blake3", feature = "loader-embedded")))]
            {
                let _ = hash;
                return Err(CompileError::codegen(
                    "pinned sources require cargo feature 'loader-integrity-blake3' or 'loader-embedded'",
                ));
            }
        }
        Ok(source)
    }
}

fn denied(owner: &PackageOwner, import: &str, package: &str) -> CompileError {
    CompileError::codegen(format!(
        "package {} cannot import {import}: declare {package} as its dependency",
        owner.name()
    ))
}

pub(crate) fn extension_requirement(import: &str) -> Result<&str, CompileError> {
    let (package, _) = import_path(import)?;
    if package == "__Builtin" {
        return Err(CompileError::codegen(format!(
            "extension requires cannot list internal module '{import}'; use a public library module instead"
        )));
    }
    Ok(package)
}

fn check_requires(importer: &PackageDefinition, import: &str) -> Result<(), CompileError> {
    if let ModuleSources::Extension { requires, .. } = &importer.sources
        && !requires.contains(import)
    {
        return Err(CompileError::codegen(format!(
            "extension package {} imports {import}, which its requires does not list",
            importer.owner.name()
        )));
    }
    Ok(())
}

fn identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '\'')
}

/// Validate a published, dependency or extension package name.
pub fn validate_package_name(name: &str) -> Result<(), CompileError> {
    if name == "Proj" || name.starts_with("__") || !identifier(name) {
        return Err(CompileError::codegen(format!(
            "invalid or reserved package name '{name}'; choose an upper-case package name other than Proj or __Builtin"
        )));
    }
    Ok(())
}

pub(crate) fn import_path(import: &str) -> Result<(&str, &str), CompileError> {
    let Some((package, module)) = import.split_once('.') else {
        return Err(CompileError::codegen(format!(
            "named import '{import}' must use Package.Module[.Module...]"
        )));
    };
    if package != "__Builtin" && !identifier(package) {
        return Err(CompileError::codegen(format!(
            "invalid import package '{package}'"
        )));
    }
    module_file(module)?;
    Ok((package, module))
}

/// Validated path below a package's module directory, including `.hml`.
pub fn module_file(module: &str) -> Result<PathBuf, CompileError> {
    let mut path = PathBuf::new();
    for segment in module.split('.') {
        if !identifier(segment) {
            return Err(CompileError::codegen(format!(
                "invalid module path '{module}'; use upper-case identifiers separated by dots"
            )));
        }
        path.push(segment);
    }
    path.set_extension("hml");
    Ok(path)
}

fn normalized_hash(hash: &str) -> Result<String, CompileError> {
    let hash = normalize_blake3(hash);
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CompileError::codegen(
            "a pinned module needs a 64-digit BLAKE3 hash",
        ));
    }
    Ok(hash)
}

/// The error for an import with no owning package, shared by the catalog and
/// the compiler's live `Proj` resolution.
pub(crate) fn missing_project(import: &str) -> CompileError {
    CompileError::codegen(format!(
        "import {import} requires an owning package; create hiko.toml"
    ))
}

/// A project owner's module file for `module` under `root`/src, with the
/// exact-spelling and symlink checks both resolution paths share.
pub(crate) fn project_module_file(
    root: &Path,
    module: &str,
    import: &str,
    owner: &str,
) -> Result<PathBuf, CompileError> {
    let relative = Path::new("src").join(module_file(module)?);
    checked_module_file(root, &relative, import, owner)
}

/// Check each written component rather than accepting case-folding or symlinks.
pub(crate) fn checked_module_file(
    root: &Path,
    relative: &Path,
    import: &str,
    owner: &str,
) -> Result<PathBuf, CompileError> {
    checked_module_path(root, relative, import, owner, false)?.ok_or_else(|| {
        CompileError::codegen(format!(
            "module {import} is missing from package {owner}: expected {} (exact spelling required)",
            root.join(relative).display()
        ))
    })
}

/// A locked package's module file under an embedder's local package root. An
/// absent override may use the verified cache, but a present path must obey the
/// same spelling/symlink rules as project and catalog module sources.
#[cfg(feature = "loader-integrity-blake3")]
pub(crate) fn local_package_module_file(
    root: &Path,
    package: &str,
    version: &str,
    module: &str,
    import: &str,
) -> Result<Option<PathBuf>, CompileError> {
    let relative = Path::new(&format!("{package}-v{version}"))
        .join("modules")
        .join(module_file(module)?);
    checked_module_path(root, &relative, import, package, true)
}

fn checked_module_path(
    root: &Path,
    relative: &Path,
    import: &str,
    owner: &str,
    allow_missing: bool,
) -> Result<Option<PathBuf>, CompileError> {
    let expected = root.join(relative);
    let mut path = root.to_path_buf();
    for component in relative.components() {
        if !matches!(component, std::path::Component::Normal(_)) {
            return Err(CompileError::codegen(format!(
                "module {import} in package {owner} has an invalid source path '{}'; use a plain path under the package source root",
                relative.display()
            )));
        }
        let wanted = component.as_os_str();
        let entries = match std::fs::read_dir(&path) {
            Ok(entries) => entries,
            Err(error) if allow_missing && error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(None);
            }
            Err(error) => {
                return Err(CompileError::codegen(format!(
                    "cannot resolve module {import} in package {owner}: expected {}: {error}",
                    expected.display()
                )));
            }
        };
        let mut found = None;
        let mut wrong_case = false;
        for entry in entries {
            let entry = entry.map_err(|e| {
                CompileError::codegen(format!(
                    "cannot inspect package directory '{}': {e}",
                    path.display()
                ))
            })?;
            if entry.file_name() == wanted {
                found = Some(entry);
                break;
            }
            wrong_case |= allow_missing
                && entry
                    .file_name()
                    .as_encoded_bytes()
                    .eq_ignore_ascii_case(wanted.as_encoded_bytes());
        }
        if allow_missing && found.is_none() && !wrong_case {
            return Ok(None);
        }
        let entry = found.ok_or_else(|| CompileError::codegen(format!(
            "module {import} is missing from package {owner}: expected {} (exact spelling required)", expected.display()
        )))?;
        let kind = entry.file_type().map_err(|e| {
            CompileError::codegen(format!(
                "cannot inspect module path '{}': {e}",
                entry.path().display()
            ))
        })?;
        if kind.is_symlink() {
            return Err(CompileError::codegen(format!(
                "module {import} in package {owner} resolves through a symlink at '{}'; use a plain path under the package source root",
                entry.path().display()
            )));
        }
        path = entry.path();
    }
    if !path.is_file() {
        return Err(CompileError::codegen(format!(
            "module {import} is missing from package {owner}: expected {}",
            expected.display()
        )));
    }
    Ok(Some(path))
}
