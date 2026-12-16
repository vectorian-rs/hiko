//! One host-owned registration for the compiler, VM and generated crates.
use std::collections::HashSet;
use std::path::{Component, Path};
use std::sync::Arc;

use hiko_compile::compiler::ModuleLoaderOptions;
use hiko_compile::package::ModuleCatalog;
use hiko_vm::config::{PreparedRun, RunConfig};
use hiko_vm::extension::{Extension, NativeHost};

/// Static registration. Use [`provider!`](crate::provider) to bind the Rust
/// export used in generated crates to the same static as the driver.
pub struct Provider {
    pub extension: &'static Extension,
    pub package: &'static str,
    /// Crate directory relative to --hiko-path, or an absolute host path.
    pub directory: &'static str,
    /// BLAKE3 of the provider sources used to build this host.
    pub source_hash: &'static str,
    pub export: &'static str,
    /// Check the same table as configure, without initialization, output or I/O.
    pub validate_config: fn(&toml::Value) -> Result<(), String>,
}

#[macro_export]
macro_rules! provider {
    ($package:literal, $directory:expr, $krate:ident :: $export:ident, $validate:path, $hash:expr $(,)?) => {
        $crate::Provider {
            extension: &$krate::$export,
            validate_config: $validate,
            package: $package,
            source_hash: $hash,
            directory: $directory,
            export: concat!(stringify!($krate), "::", stringify!($export)),
        }
    };
}

#[derive(Default)]
pub(crate) struct Host {
    pub native: NativeHost,
    pub providers: &'static [Provider],
    pub linked: Vec<&'static Extension>,
    pub bundled: Option<fn() -> Arc<ModuleCatalog>>,
}

fn identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name != "_"
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

impl Host {
    pub fn new(
        providers: &'static [Provider],
        bundled: Option<fn() -> Arc<ModuleCatalog>>,
        native: NativeHost,
    ) -> Result<Self, String> {
        let mut crates = HashSet::new();
        let mut linked = Vec::new();
        for p in providers {
            let ext = p.extension;
            let krate = p.package.replace('-', "_");
            if !identifier(&krate)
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
                || !p.export.split_once("::").is_some_and(|(k, symbol)| {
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
            bundled,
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
                .find(|p| p.extension.name == extension.name)
                .expect("linked extensions come from the provider catalog");
            (provider.validate_config)(&config.extensions[extension.name])?;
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
            bundled: self.bundled.map(|load| load()),
            ..Default::default()
        };
        (options, prepared)
    }
}
