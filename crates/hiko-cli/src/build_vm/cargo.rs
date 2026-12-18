use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use super::providers;
use crate::Provider;

fn dependency_path(dir: &Path) -> Result<toml::Value, String> {
    let path = dir
        .to_str()
        .ok_or("Cargo dependency path must be valid UTF-8")?;
    Ok(toml::Value::String(path.into()))
}

pub(super) fn cargo_toml(
    name: &str,
    hiko_path: Option<&Path>,
    sealed: bool,
    extensions: &[&Provider],
) -> Result<String, String> {
    let version = env!("CARGO_PKG_VERSION");
    let source = |krate: &str| -> Result<String, String> {
        match hiko_path {
            Some(repo) => {
                let dir = repo.join("crates").join(krate);
                let dir = fs::canonicalize(&dir)
                    .map_err(|e| format!("--hiko-path: cannot find '{}': {e}", dir.display()))?;
                Ok(format!("path = {}", dependency_path(&dir)?))
            }
            None => Ok(format!("version = \"{version}\"")),
        }
    };
    let mut toml = format!(
        "[workspace]\n\n[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nhiko-syntax = {{ {} }}\n",
        source("hiko-syntax")?
    );
    if sealed {
        // No HTTP loader: a sealed artifact cannot fetch modules.
        writeln!(
            toml,
            "hiko-compile = {{ {}, default-features = false, features = [\"builtin-all\", \"loader-embedded\"] }}",
            source("hiko-compile")?
        )
        .unwrap();
    } else {
        writeln!(
            toml,
            "hiko-compile = {{ {}, features = [\"builtin-all\"] }}",
            source("hiko-compile")?
        )
        .unwrap();
    }
    writeln!(
        toml,
        "hiko-vm = {{ {}, features = [\"builtin-all\"] }}",
        source("hiko-vm")?
    )
    .unwrap();
    for provider in extensions {
        let krate = provider.export.package;
        // Even an absolute provider must share the generated host's hiko-vm.
        let repo = hiko_path.ok_or_else(|| {
            format!(
                "provider '{krate}' requires --hiko-path <checkout> pointing to its Hiko checkout"
            )
        })?;
        let dir = repo.join(provider.directory);
        let dir = fs::canonicalize(&dir)
            .map_err(|e| format!("cannot find provider '{krate}' in {}: {e}", dir.display()))?;
        let path = dependency_path(&dir)?;
        let features = providers::verified_features(provider, &dir)?;
        writeln!(
            toml,
            "{krate} = {{ path = {path}, default-features = false, features = {features} }}"
        )
        .unwrap();
    }
    if sealed {
        toml.push_str("\n[build-dependencies]\nblake3 = \"1\"\n");
    }
    Ok(toml)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn dependency_paths_cannot_change_spelling() {
        use std::os::unix::ffi::OsStrExt;
        let invalid = Path::new(std::ffi::OsStr::from_bytes(b"non-utf8-\xff"));
        assert!(dependency_path(invalid).unwrap_err().contains("UTF-8"));
        let valid = Path::new(r#"with 'quotes' and a "backslash\""#);
        let manifest: toml::Table = format!("path = {}", dependency_path(valid).unwrap())
            .parse()
            .unwrap();
        assert_eq!(manifest["path"].as_str(), valid.to_str());
    }

    #[test]
    fn provider_names_reserve_the_generated_runtime_dependencies() {
        use hiko_vm::extension::valid_provider_name;
        for sealed in [false, true] {
            let manifest: toml::Table = cargo_toml("test_host", None, sealed, &[])
                .unwrap()
                .parse()
                .unwrap();
            let deps = manifest["dependencies"].as_table().unwrap();
            for name in deps.keys() {
                assert!(!valid_provider_name(&name.replace('-', "_")), "{name}");
            }
            assert!(!deps.contains_key("toml") && valid_provider_name("toml"));
        }
    }
}
