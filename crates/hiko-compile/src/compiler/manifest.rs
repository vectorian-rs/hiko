use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use super::LockedPackage;
#[cfg(feature = "loader-integrity-blake3")]
use super::{
    CompileError, INSTALL_REWRITES_LOCKFILE, loader_error_fix, toml_error_text,
    validate_package_name,
};

#[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
#[derive(Debug, Clone)]
pub(super) struct ImportLoaderConfig {
    pub(super) manifest_path: PathBuf,
    pub(super) lockfile_path: PathBuf,
    pub(super) manifest: ImportProjectManifest,
}

#[cfg_attr(not(feature = "loader-integrity-blake3"), allow(dead_code))]
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ImportManifestDefaults {
    lockfile: Option<String>,
    /// Module cache directory, relative to the manifest's directory.
    pub(super) lib_cache: Option<String>,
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
pub(super) struct ImportProjectManifest {
    #[serde(default)]
    #[serde(rename = "project")]
    _project: toml::Table,
    #[serde(default)]
    pub(super) defaults: ImportManifestDefaults,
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
pub(super) struct ImportLockfile {
    schema_version: u32,
    #[serde(default)]
    pub(super) packages: HashMap<String, LockedPackage>,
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
pub(super) fn find_project_manifest_path(entry_file: &Path) -> Option<PathBuf> {
    entry_file.parent().and_then(find_project_manifest_from)
}

#[cfg(feature = "loader-integrity-blake3")]
pub(super) fn load_import_loader_config(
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
pub(super) fn read_lockfile(lockfile_path: &Path) -> Result<ImportLockfile, CompileError> {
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
pub(super) fn validate_lockfile_against_manifest(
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
pub(super) fn validate_remote_base_url(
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
