use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    process,
};

use hiko_compile::compiler::{
    bounded_lockfile_path, bounded_project_path, find_project_manifest_from, toml_error_text,
};
use hiko_vm::config::RunConfig;
use serde::Deserialize;

use crate::args::ScriptOptions;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ManifestDefaults {
    policy: Option<String>,
    lockfile: Option<String>,
    /// Read by the compiler's module loader.
    #[serde(rename = "lib_cache")]
    _lib_cache: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestPolicy {
    path: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ProjectManifest {
    #[serde(default)]
    #[serde(rename = "project")]
    _project: toml::Table,
    #[serde(default)]
    defaults: ManifestDefaults,
    #[serde(default)]
    #[serde(rename = "registries")]
    _registries: toml::Table,
    #[serde(default)]
    #[serde(rename = "dependencies")]
    _dependencies: toml::Table,
    #[serde(default)]
    policies: HashMap<String, ManifestPolicy>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ManifestSource {
    ExplicitConfig,
    AutoDiscovered,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ResolvedPolicy {
    pub(super) manifest_path: PathBuf,
    pub(super) manifest_source: ManifestSource,
    pub(super) policy_name: String,
    pub(super) policy_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RuntimeSurface {
    CheckOnly,
    Policy(ResolvedPolicy),
}

impl ResolvedPolicy {
    fn source_label(&self) -> &'static str {
        match self.manifest_source {
            ManifestSource::ExplicitConfig => "--config",
            ManifestSource::AutoDiscovered => "auto-discovered hiko.toml",
        }
    }

    fn describe(&self) -> String {
        format!(
            "using policy '{}' from '{}' (manifest: '{}', source: {})",
            self.policy_name,
            self.policy_path.display(),
            self.manifest_path.display(),
            self.source_label()
        )
    }

    pub(super) fn error_context(&self) -> String {
        format!(
            "policy '{}' from '{}'",
            self.policy_name,
            self.policy_path.display()
        )
    }
}

impl RuntimeSurface {
    pub(super) fn describe(&self) -> String {
        match self {
            Self::CheckOnly => "checking core builtins without a runtime policy".to_string(),
            Self::Policy(policy) => policy.describe(),
        }
    }
}

/// Applies the lockfile bound to the project of the script at `path`, so a
/// script with no import meets it too. Reads no lockfile.
pub(super) fn check_script_project(path: &Path) -> Result<(), String> {
    let script = fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path));
    let Some(manifest_path) = script.parent().and_then(find_project_manifest_from) else {
        return Ok(());
    };
    let manifest = load_project_manifest(&manifest_path)?;
    bounded_lockfile_path(&manifest_path, manifest.defaults.lockfile.as_deref()).map(|_| ())
}

pub(super) fn load_policy_config(policy: &ResolvedPolicy) -> RunConfig {
    load_run_config(
        &policy.policy_path,
        &format!("policy '{}'", policy.policy_name),
    )
}

/// Loads the run config, or `None` for checking without a policy.
pub(super) fn load_surface_config(surface: &RuntimeSurface) -> Option<RunConfig> {
    match surface {
        RuntimeSurface::CheckOnly => None,
        RuntimeSurface::Policy(policy) => Some(load_policy_config(policy)),
    }
}

pub(super) fn read_run_config(path: &Path, label: &str) -> Result<RunConfig, String> {
    let toml = fs::read_to_string(path)
        .map_err(|e| format!("error: cannot read {}: {e}", path.display()))?;
    RunConfig::from_toml(&toml).map_err(|e| format!("Invalid {label} '{}': {e}", path.display()))
}

pub(super) fn load_run_config(path: &Path, label: &str) -> RunConfig {
    read_run_config(path, label).unwrap_or_else(|message| {
        eprintln!("{message}");
        process::exit(1);
    })
}

fn load_project_manifest(path: &Path) -> Result<ProjectManifest, String> {
    let toml = fs::read_to_string(path)
        .map_err(|e| format!("Cannot read project manifest '{}': {e}", path.display()))?;
    toml::from_str(&toml).map_err(|e| {
        format!(
            "Invalid project manifest '{}': {}",
            path.display(),
            toml_error_text(&e, &toml)
        )
    })
}

pub(super) fn resolve_policy_from_manifest(
    manifest_path: &Path,
    manifest_source: ManifestSource,
    policy_name: Option<&str>,
) -> Result<ResolvedPolicy, String> {
    let manifest = load_project_manifest(manifest_path)?;
    let selected = if let Some(policy_name) = policy_name {
        policy_name.to_string()
    } else {
        match manifest.defaults.policy.clone() {
            Some(policy) => policy,
            None => {
                return Err(format!(
                    "Project manifest '{}' does not define defaults.policy; pass --policy <name>",
                    manifest_path.display()
                ));
            }
        }
    };

    let policy = manifest.policies.get(&selected).ok_or_else(|| {
        format!(
            "Project manifest '{}' does not define policy '{}'",
            manifest_path.display(),
            selected
        )
    })?;

    let policy_path = bounded_project_path(manifest_path, "policy path", &policy.path)?;
    Ok(ResolvedPolicy {
        manifest_path: manifest_path.to_path_buf(),
        manifest_source,
        policy_name: selected,
        policy_path,
    })
}

pub(super) fn resolve_runtime_surface(options: &ScriptOptions) -> RuntimeSurface {
    let cwd = env::current_dir().unwrap_or_else(|e| {
        eprintln!("Cannot determine current working directory: {e}");
        process::exit(1);
    });

    let (manifest_path, manifest_source) = if let Some(config_path) = &options.config_path {
        (PathBuf::from(config_path), ManifestSource::ExplicitConfig)
    } else if let Some(path) = auto_project_manifest(options.script_path.as_deref(), &cwd)
        .unwrap_or_else(|message| {
            eprintln!("{message}");
            process::exit(1);
        })
    {
        (path, ManifestSource::AutoDiscovered)
    } else {
        if let Some(policy_name) = &options.policy_name {
            eprintln!("No hiko.toml found while resolving policy '{policy_name}'");
            process::exit(1);
        }
        return RuntimeSurface::CheckOnly;
    };

    match resolve_policy_from_manifest(
        &manifest_path,
        manifest_source,
        options.policy_name.as_deref(),
    ) {
        Ok(policy) => RuntimeSurface::Policy(policy),
        Err(err) => {
            eprintln!("{err}");
            process::exit(1);
        }
    }
}

/// Auto-selection derives authority from the real script, never an alias or
/// an unrelated working directory. Explicit --config bypasses this selection.
pub(super) fn auto_project_manifest(
    script: Option<&str>,
    cwd: &Path,
) -> Result<Option<PathBuf>, String> {
    let cwd = fs::canonicalize(cwd)
        .map_err(|e| format!("Cannot resolve working directory '{}': {e}", cwd.display()))?;
    let Some(script) = script else {
        return Ok(find_project_manifest_from(&cwd));
    };
    let script =
        fs::canonicalize(script).map_err(|e| format!("Cannot read script '{script}': {e}"))?;
    let manifest = script.parent().and_then(find_project_manifest_from);
    if let Some(manifest) = &manifest
        && !cwd.starts_with(manifest.parent().expect("manifest has a directory"))
    {
        return Err(format!(
            "Working directory '{}' is outside script project '{}'; select policy explicitly with --config '{}' [--policy <name>]",
            cwd.display(),
            manifest.display(),
            manifest.display()
        ));
    }
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::temp_dir;

    #[test]
    fn manifest_accepts_lib_cache() {
        let manifest: super::ProjectManifest = toml::from_str(
            "[defaults]\npolicy = \"p\"\nlockfile = \"hiko.lock.toml\"\nlib_cache = \".cache\"\n",
        )
        .expect("lib_cache is a known [defaults] key");
        assert_eq!(manifest.defaults.policy.as_deref(), Some("p"));
    }

    #[test]
    fn resolve_policy_from_manifest_default_policy() {
        let root = temp_dir("manifest-default-policy");
        fs::create_dir_all(root.join("policies")).unwrap();
        let manifest = root.join("hiko.toml");
        fs::write(
            &manifest,
            r#"
[project]
name = "demo"

[defaults]
policy = "software-developer-role"

[policies.software-developer-role]
path = "policies/user.toml"
"#,
        )
        .unwrap();
        fs::write(root.join("policies/user.toml"), "").unwrap();

        let resolved =
            resolve_policy_from_manifest(&manifest, ManifestSource::AutoDiscovered, None)
                .expect("manifest resolution should succeed");
        assert_eq!(resolved.policy_name, "software-developer-role");
        assert_eq!(resolved.policy_path, root.join("policies/user.toml"));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn resolve_policy_from_manifest_named_policy() {
        let root = temp_dir("manifest-named-policy");
        fs::create_dir_all(root.join("policies")).unwrap();
        let manifest = root.join("hiko.toml");
        fs::write(
            &manifest,
            r#"
[project]
name = "demo"

[defaults]
policy = "software-developer-role"

[policies.software-developer-role]
path = "policies/user.toml"

[policies.docs-writer]
path = "policies/agent.toml"
"#,
        )
        .unwrap();
        fs::write(root.join("policies/user.toml"), "").unwrap();
        fs::write(root.join("policies/agent.toml"), "").unwrap();

        let resolved = resolve_policy_from_manifest(
            &manifest,
            ManifestSource::AutoDiscovered,
            Some("docs-writer"),
        )
        .expect("manifest resolution should succeed");
        assert_eq!(resolved.policy_name, "docs-writer");
        assert_eq!(resolved.policy_path, root.join("policies/agent.toml"));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn resolve_policy_from_manifest_without_default_errors() {
        let root = temp_dir("manifest-no-default");
        let manifest = root.join("hiko.toml");
        fs::write(
            &manifest,
            r#"
[project]
name = "demo"
"#,
        )
        .unwrap();

        let err = resolve_policy_from_manifest(&manifest, ManifestSource::AutoDiscovered, None)
            .expect_err("manifest without default should require explicit --policy");
        assert!(err.contains("defaults.policy"));

        let _ = fs::remove_dir_all(root);
    }
}
