use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use hiko_common::blake3_hex;
use serde::Deserialize;

use crate::{
    DynError,
    exports::{ExportItem, extract_exports},
    highlight::highlight_source,
    invalid_input,
};

#[derive(Debug, Deserialize)]
pub(super) struct PackageManifest {
    pub(super) name: String,
    pub(super) version: String,
    modules: BTreeMap<String, String>,
}

#[derive(Debug)]
pub(super) struct PackageInfo {
    pub(super) manifest: PackageManifest,
    pub(super) dir_name: String,
    pub(super) dir: PathBuf,
    pub(super) modules_dir: PathBuf,
    pub(super) modules: Vec<ModuleInfo>,
}

#[derive(Debug)]
pub(super) struct ModuleInfo {
    pub(super) name: String,
    pub(super) hash: String,
    pub(super) docs_exists: bool,
    pub(super) docs_path: PathBuf,
    pub(super) source_page_path: PathBuf,
    pub(super) exports: Vec<ExportItem>,
    pub(super) highlighted_html: String,
}

pub(super) fn collect_packages(libraries_root: &Path) -> Result<Vec<PackageInfo>, DynError> {
    let mut packages = Vec::new();

    for entry in fs::read_dir(libraries_root)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }

        let package_toml = path.join("package.toml");
        if !package_toml.exists() {
            continue;
        }

        packages.push(load_package(&path)?);
    }

    Ok(packages)
}

fn load_package(package_dir: &Path) -> Result<PackageInfo, DynError> {
    let manifest_text = fs::read_to_string(package_dir.join("package.toml"))?;
    let manifest: PackageManifest = toml::from_str(&manifest_text)?;
    let modules_dir = package_dir.join("modules");
    let dir_name = package_dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| invalid_input("package directory must have a valid UTF-8 name"))?
        .to_owned();

    let manifest_names: BTreeSet<_> = manifest.modules.keys().cloned().collect();
    let mut actual_names = BTreeSet::new();

    for entry in fs::read_dir(&modules_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("hml") {
            continue;
        }

        let module_name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| invalid_input("module filename must be valid UTF-8"))?
            .to_owned();
        actual_names.insert(module_name);
    }

    let missing: Vec<_> = manifest_names.difference(&actual_names).cloned().collect();
    if !missing.is_empty() {
        return Err(invalid_input(format!(
            "package {} is missing module files for: {}",
            manifest.name,
            missing.join(", ")
        ))
        .into());
    }

    let extra: Vec<_> = actual_names.difference(&manifest_names).cloned().collect();
    if !extra.is_empty() {
        return Err(invalid_input(format!(
            "package {} has unlisted module files: {}",
            manifest.name,
            extra.join(", ")
        ))
        .into());
    }

    let mut modules = Vec::new();
    for (module_name, expected_hash) in &manifest.modules {
        let source_path = modules_dir.join(format!("{module_name}.hml"));
        let raw_source = fs::read_to_string(&source_path)?;
        let actual_hash = format!("blake3:{}", blake3_hex(raw_source.as_bytes()));
        if &actual_hash != expected_hash {
            return Err(invalid_input(format!(
                "hash mismatch for {}.{}: expected {}, got {}",
                manifest.name, module_name, expected_hash, actual_hash
            ))
            .into());
        }

        let highlighted_html = highlight_source(&raw_source).map_err(|error| {
            invalid_input(format!(
                "failed to highlight {}.{}: {error}",
                manifest.name, module_name
            ))
        })?;
        let exports = extract_exports(&raw_source, module_name).map_err(|error| {
            invalid_input(format!(
                "failed to extract exports for {}.{}: {error}",
                manifest.name, module_name
            ))
        })?;
        let docs_path = modules_dir.join(format!("{module_name}.html"));
        let source_page_path = modules_dir.join(format!("{module_name}.source.html"));

        modules.push(ModuleInfo {
            name: module_name.clone(),
            hash: actual_hash,
            docs_exists: docs_path.exists(),
            docs_path,
            source_page_path,
            exports,
            highlighted_html,
        });
    }

    Ok(PackageInfo {
        manifest,
        dir_name,
        dir: package_dir.to_path_buf(),
        modules_dir,
        modules,
    })
}
