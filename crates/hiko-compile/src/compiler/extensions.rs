use std::collections::{HashMap, HashSet};

use hiko_types::infer::InferCtx;

use super::{
    CompileError, Compiler, ExtensionProvenance, ExtensionRequires, ExtensionSurface, ImportKey,
    ImportSourceKey, codegen_message, split_import_name,
};
#[cfg(feature = "loader-integrity-blake3")]
use super::{PACKAGE_ENTRY_AND_INSTALL, declare_package_fix, find_project_manifest_path};

impl ExtensionSurface {
    /// Check the provider namespace and native basis without a script.
    pub fn validate(&self) -> Result<(), String> {
        self.package_providers().map_err(codegen_message)?;
        self.bind_basis(&mut InferCtx::new())
    }

    pub(super) fn bind_basis(&self, basis: &mut InferCtx) -> Result<(), String> {
        for ty in &self.types {
            basis.add_opaque_type(ty)?;
        }
        for (name, signature) in &self.builtins {
            basis.bind_extension_builtin(name, *signature)?;
        }
        Ok(())
    }

    pub(super) fn package_providers(&self) -> Result<HashMap<&str, &str>, CompileError> {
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

    pub(super) fn module(&self, import_name: &str) -> Option<(&'static str, &'static str)> {
        self.modules
            .iter()
            .find(|(name, _)| *name == import_name)
            .copied()
    }

    pub(super) fn requires_for(&self, module: &str) -> Option<ExtensionRequires> {
        self.requires
            .iter()
            .find(|r| r.modules.iter().any(|(name, _)| *name == module))
            .copied()
    }

    pub(super) fn has_builtin(&self, name: &str) -> bool {
        self.builtins.iter().any(|(builtin, _)| *builtin == name)
    }
}

/// `importer`, as an error about an extension module names it.
fn extension_module(requires: &ExtensionRequires, importer: &str) -> String {
    format!("module {importer} of extension '{}'", requires.extension)
}

/// `error` from loading `import`; when `extension`'s module imported it, the
/// error names that module and ends in `fix`.
#[cfg(any(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
pub(super) fn in_extension_module(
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

impl Compiler {
    #[cfg(feature = "loader-integrity-blake3")]
    pub(super) fn check_extension_collisions<'a>(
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

    /// `import`, a library module that the extension module `importer`
    /// imports, is listed in `requires` and available: embedded in a sealed
    /// artifact, or pinned in the project's lockfile. The error names the
    /// extension rather than an import the user never wrote.
    pub(super) fn check_extension_import(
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

    /// The extension whose module `key` is, with that module's name.
    pub(super) fn extension_of(
        &self,
        key: &ImportKey,
    ) -> Option<(ExtensionRequires, &'static str)> {
        match &key.source {
            ImportSourceKey::Synthetic(name) => self
                .loader_options
                .extensions
                .requires_for(name)
                .map(|requires| (requires, *name)),
            _ => None,
        }
    }

    pub(super) fn install_extension_basis(&mut self) -> Result<(), CompileError> {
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

    pub(super) fn is_authorized_raw_builtin(&self, name: &str) -> bool {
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
}
