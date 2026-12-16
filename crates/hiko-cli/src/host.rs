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
        let mut crates = HashSet::new();
        let mut linked = Vec::new();
        for p in providers {
            let ext = p.export.extension;
            let krate = p.export.package.replace('-', "_");
            if !std::ptr::eq(p.export, p.export.declaration)
                || !identifier(&krate)
                || crate::build_vm::reserved_package(&krate)
                || matches!(
                    krate.as_str(),
                    "toml" | "hiko_compile" | "hiko_syntax" | "hiko_vm"
                )
                || p.source_hash.len() != 64
                || !p.source_hash.bytes().all(|c| c.is_ascii_hexdigit())
                || p.directory.is_empty()
                || Path::new(p.directory)
                    .components()
                    .any(|c| c == Component::ParentDir)
                || !p
                    .export
                    .path
                    .strip_prefix("::")
                    .and_then(|path| path.split_once("::"))
                    .is_some_and(|(k, symbol)| {
                        k == krate
                            && identifier(symbol)
                            && !crate::build_vm::RUST_KEYWORDS.contains(&symbol)
                    })
            {
                return Err(format!(
                    "invalid host registration for extension '{}'",
                    ext.name
                ));
            }
            if !crates.insert(krate) {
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

    /// Inventory validates policy without creating provider state.
    pub fn inventory(&self, config: &RunConfig) -> Result<Vec<&'static Extension>, String> {
        let selected = config.configured_extensions(&self.linked)?;
        for extension in &selected {
            self.native.require_trusted()?;
            let provider = self
                .providers
                .iter()
                .find(|p| p.export.extension.name == extension.name)
                .expect("linked extensions come from the provider catalog");
            (provider.export.validate_config)(&config.extensions[extension.name])?;
        }
        Ok(selected)
    }

    pub fn configured<'a>(&self, config: &'a RunConfig) -> Result<PreparedRun<'a>, String> {
        config.prepare_extensions(&self.linked, self.native)
    }

    pub fn prepare<'a>(&self, config: &'a RunConfig) -> (ModuleLoaderOptions, PreparedRun<'a>) {
        let prepared = self.configured(config).unwrap_or_else(super::fail);
        let options = ModuleLoaderOptions {
            extensions: Extension::compile_surface(&prepared.extensions()),
            bundled: self.bundled.clone(),
            ..Default::default()
        };
        (options, prepared)
    }
}
