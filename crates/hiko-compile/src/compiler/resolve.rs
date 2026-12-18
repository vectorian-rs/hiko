//! Select the source an importer may load. Interface reuse belongs to the compiler passes.

use std::collections::{HashMap, HashSet};
#[cfg(any(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
use std::path::PathBuf;

use super::{
    CompileError, Compiler, EmbeddedModule, EmbeddedSources, ExtensionRequires, PackageOwner,
    ResolvedImport, checked_builtin_module, split_import_name,
};
#[cfg(feature = "loader-integrity-blake3")]
use super::{
    ImportLockfile,
    cache::default_module_cache_dir,
    codegen_message, declare_package_fix, load_import_loader_config,
    manifest::{read_lockfile, validate_lockfile_against_manifest},
    module_cache_path, project_module_cache_dir,
};
#[cfg(feature = "loader-embedded")]
use super::{ImportSourceKey, ScriptProject};
#[cfg(any(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
use super::{extensions::in_extension_module, normalize_blake3, verify_blake3};
use hiko_builtin_meta::is_internal_builtin_package;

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

impl Compiler {
    /// Validate supplied metadata before any module can shadow a namespace.
    pub(super) fn validate_package_metadata(&self) -> Result<(), CompileError> {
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

    pub(super) fn resolve_named_import(
        &mut self,
        module_name: &str,
    ) -> Result<ResolvedImport, CompileError> {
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

    /// Remote imports need the verified loader; `loader-integrity-blake3`
    /// enables `loader-http` and `loader-named-imports` too.
    #[cfg(not(feature = "loader-integrity-blake3"))]
    pub(super) fn resolve_external_named_import(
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
    pub(super) fn resolve_external_named_import(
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

    #[cfg(feature = "loader-integrity-blake3")]
    pub(super) fn ensure_import_loader(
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
}
