//! One host-owned registration for the compiler, VM and generated crates.
use std::collections::HashSet;
use std::path::{Component, Path};
use std::sync::Arc;

use hiko_compile::compiler::ModuleLoaderOptions;
use hiko_compile::package::ModuleCatalog;
use hiko_vm::config::RunConfig;
use hiko_vm::extension::{Extension, NativeHost};

/// Static registration. Use [`provider!`](crate::provider) to bind the Rust
/// export used in generated crates to the same static as the driver.
pub struct Provider {
    pub extension: &'static Extension,
    pub package: &'static str,
    /// Crate directory relative to --hiko-path, or an absolute host path.
    pub directory: &'static str,
    pub export: &'static str,
}

#[macro_export]
macro_rules! provider {
    ($package:literal, $directory:expr, $krate:ident :: $export:ident) => {
        $crate::Provider {
            extension: &$krate::$export,
            package: $package,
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
    pub bundled: Option<Arc<ModuleCatalog>>,
}

fn identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name != "_"
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

impl Host {
    pub fn new(
        providers: &'static [Provider],
        bundled: Option<ModuleCatalog>,
        native: NativeHost,
    ) -> Result<Self, String> {
        let mut crates = HashSet::new();
        let mut linked = Vec::new();
        for p in providers {
            let ext = p.extension;
            let krate = p.package.replace('-', "_");
            if !identifier(&krate)
                || crate::build_vm::RESERVED_NAMES.contains(&krate.as_str())
                || matches!(
                    krate.as_str(),
                    "toml" | "hiko_compile" | "hiko_syntax" | "hiko_vm"
                )
                || p.directory.is_empty()
                || Path::new(p.directory)
                    .components()
                    .any(|c| c == Component::ParentDir)
                || !p.export.split_once("::").is_some_and(|(k, symbol)| {
                    k == krate
                        && identifier(symbol)
                        && !crate::build_vm::RESERVED_NAMES.contains(&symbol)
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
            bundled: bundled.map(Arc::new),
        })
    }

    pub fn configured(&self, config: &RunConfig) -> Result<Vec<&'static Extension>, String> {
        let selected = config.configured_extensions(&self.linked)?;
        for ext in &selected {
            self.native.require_trusted()?;
            (ext.configure)(&config.extensions[ext.name])
                .map_err(|e| format!("[extensions.{}]: {e}", ext.name))?;
        }
        Ok(selected)
    }

    pub fn loader(&self, config: Option<&RunConfig>) -> ModuleLoaderOptions {
        let selected = config
            .map(|c| self.configured(c).unwrap_or_else(super::fail))
            .unwrap_or_default();
        ModuleLoaderOptions {
            extensions: Extension::compile_surface(&selected),
            bundled: self.bundled.clone(),
            ..Default::default()
        }
    }
}
