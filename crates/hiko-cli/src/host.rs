//! One host-owned registration for the compiler, VM and generated crates.
use std::collections::HashSet;
use std::path::{Component, Path};
use std::sync::{Arc, LazyLock};

use hiko_compile::compiler::ModuleLoaderOptions;
use hiko_compile::package::ModuleCatalog;
use hiko_vm::config::{PreparedRun, RunConfig};
use hiko_vm::extension::{Extension, NativeHost};

/// Host source pin for one static export. The library, not the host, binds
/// its Rust path, extension, validator and Cargo feature selection.
///
/// ```compile_fail,E0616
/// fn substitute(p: &mut hiko_cli::Provider) { p.export.path = "::other::OTHER"; }
/// ```
pub struct Provider {
    pub(crate) export: &'static hiko_vm::extension::ProviderExport,
    pub(crate) directory: &'static str,
    pub(crate) source_hash: &'static str,
}

impl Provider {
    pub const fn new(
        export: &'static hiko_vm::extension::ProviderExport,
        directory: &'static str,
        source_hash: &'static str,
    ) -> Self {
        Self {
            export,
            directory,
            source_hash,
        }
    }
}

#[derive(Default)]
pub(crate) struct Host {
    pub native: NativeHost,
    pub providers: &'static [Provider],
    pub linked: Vec<&'static Extension>,
    pub bundled: Option<Arc<LazyLock<ModuleCatalog>>>,
}

fn identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name != "_"
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

impl Host {
    pub fn new(
        providers: &'static [Provider],
        bundled: Option<fn() -> ModuleCatalog>,
        native: NativeHost,
    ) -> Result<Self, String> {
        let mut packages = HashSet::new();
        let mut crates = HashSet::new();
        let mut linked = Vec::new();
        for p in providers {
            let ext = p.export.extension;
            let package = p.export.package.replace('-', "_");
            let export = p
                .export
                .path
                .strip_prefix("::")
                .and_then(|path| path.split_once("::"));
            let (krate, symbol) = export.unwrap_or_default();
            if !std::ptr::eq(p.export, p.export.declaration)
                || !identifier(&package)
                || crate::build_vm::reserved_package(&package)
                || !identifier(krate)
                || crate::build_vm::reserved_package(krate)
                || !identifier(symbol)
                || crate::build_vm::RUST_KEYWORDS.contains(&symbol)
                || [&*package, krate].iter().any(|name| {
                    matches!(*name, "toml" | "hiko_compile" | "hiko_syntax" | "hiko_vm")
                })
                || p.source_hash.len() != 64
                || !p.source_hash.bytes().all(|c| c.is_ascii_hexdigit())
                || p.directory.is_empty()
                || Path::new(p.directory)
                    .components()
                    .any(|c| c == Component::ParentDir)
            {
                return Err(format!(
                    "invalid host registration for extension '{}'",
                    ext.name
                ));
            }
            if !packages.insert(package) || !crates.insert(krate) {
                return Err(format!("duplicate provider crate for '{}'", ext.name));
            }
            linked.push(ext);
        }
        Extension::validated_surface(&linked)?;
        Ok(Self {
            native,
            providers,
            linked,
            bundled: bundled.map(|load| Arc::new(LazyLock::new(load))),
        })
    }

    pub fn selected_providers(&self, config: &RunConfig) -> Result<Vec<&'static Provider>, String> {
        let selected = config.configured_extensions(&self.linked)?;
        Ok(selected
            .into_iter()
            .map(|extension| {
                self.providers
                    .iter()
                    .find(|p| p.export.extension.name == extension.name)
                    .expect("linked extensions come from the provider catalog")
            })
            .collect())
    }

    /// Inspection validates policy without creating provider state.
    pub fn validated_selection(
        &self,
        config: &RunConfig,
    ) -> Result<Vec<&'static Extension>, String> {
        self.selected_providers(config)?
            .into_iter()
            .map(|provider| {
                let export = provider.export;
                export.validate_table(self.native, &config.extensions[export.extension.name])?;
                Ok(export.extension)
            })
            .collect()
    }

    fn loader(&self, selected: &[&'static Extension]) -> ModuleLoaderOptions {
        ModuleLoaderOptions {
            extensions: Extension::compile_surface(selected),
            bundled: self.bundled.clone(),
            ..Default::default()
        }
    }

    pub fn inspect(&self, config: &RunConfig) -> ModuleLoaderOptions {
        self.loader(&self.validated_selection(config).unwrap_or_else(super::fail))
    }

    pub fn prepare<'a>(&self, config: &'a RunConfig) -> (ModuleLoaderOptions, PreparedRun<'a>) {
        let prepared = config
            .prepare_extensions(&self.linked, self.native)
            .unwrap_or_else(super::fail);
        (self.loader(&prepared.extensions()), prepared)
    }
}
