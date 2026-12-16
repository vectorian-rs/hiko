//! One host-owned registration for the compiler, VM and generated crates.
use std::collections::HashSet;
use std::path::{Component, Path};
use std::sync::Arc;

use hiko_compile::compiler::{ModuleLoaderOptions, codegen_message};
use hiko_compile::package::ModuleCatalog;
use hiko_vm::config::RunConfig;
use hiko_vm::extension::Extension;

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
    ) -> Result<Self, String> {
        let mut names = HashSet::new();
        let mut crates = HashSet::new();
        let mut builtins = HashSet::new();
        let mut types = hiko_types::infer::InferCtx::new();
        let mut linked = Vec::new();
        for p in providers {
            let ext = p.extension;
            let krate = p.package.replace('-', "_");
            if !identifier(ext.name)
                || !identifier(&krate)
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
            if !names.insert(ext.name) || !crates.insert(krate) {
                return Err(format!("duplicate extension or crate for '{}'", ext.name));
            }
            let mut types_in_scope = hiko_types::infer::InferCtx::new();
            for &name in ext.types {
                if !identifier(name) {
                    return Err(format!("invalid or duplicate extension type '{name}'"));
                }
                types.add_opaque_type(name)?;
                types_in_scope.add_opaque_type(name)?;
            }
            for builtin in ext.builtins {
                if !identifier(builtin.name) || !builtins.insert(builtin.name) {
                    return Err(format!(
                        "invalid or duplicate extension builtin '{}'",
                        builtin.name
                    ));
                }
                types_in_scope.bind_extension_builtin(builtin.name, builtin.signature)?;
            }
            linked.push(ext);
        }
        Extension::compile_surface(&linked)
            .validate()
            .map_err(codegen_message)?;
        Ok(Self {
            providers,
            linked,
            bundled: bundled.map(Arc::new),
        })
    }

    pub fn configured(&self, config: &RunConfig) -> Result<Vec<&'static Extension>, String> {
        let selected = config.configured_extensions(&self.linked)?;
        for ext in &selected {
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
