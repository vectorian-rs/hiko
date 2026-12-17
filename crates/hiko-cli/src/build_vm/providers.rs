use std::fs;
use std::path::Path;

use crate::Provider;

/// Verify the pinned provider before trusting its manifest and feature list.
pub(super) fn verified_features(provider: &Provider, dir: &Path) -> Result<toml::Value, String> {
    let krate = provider.export.package;
    verify_provider_source(provider, dir)?;
    let manifest = fs::read_to_string(dir.join("Cargo.toml"))
        .map_err(|e| format!("cannot read Cargo.toml for provider '{krate}': {e}"))?;
    let package: toml::Table = manifest
        .parse()
        .map_err(|e| format!("invalid Cargo.toml for provider '{krate}': {e}"))?;
    if package
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(toml::Value::as_str)
        != Some(krate)
    {
        return Err(format!(
            "expected provider package '{krate}' in {}",
            dir.display()
        ));
    }
    let default_lib = krate.replace('-', "_");
    let library = package
        .get("lib")
        .and_then(|lib| lib.get("name"))
        .and_then(toml::Value::as_str)
        .unwrap_or(&default_lib);
    if !provider.export.path.starts_with(&format!("::{library}::")) {
        return Err(format!(
            "provider library '{library}' differs from the host export for '{krate}'"
        ));
    }
    check_provider_entries(&package).map_err(|e| format!("{krate}: {e}"))?;
    provider_features(&package, provider.export.features).map_err(|e| format!("{krate}: {e}"))
}

#[cfg(feature = "cli-hash")]
fn verify_provider_source(provider: &Provider, dir: &Path) -> Result<(), String> {
    let hash = hiko_common::provider_source_hash(dir).map_err(|e| {
        format!(
            "cannot verify provider source '{}': {e}",
            provider.export.package
        )
    })?;
    if hash != provider.source_hash {
        return Err(format!(
            "provider source '{}' differs from this host; use the matching checkout or rebuild the host",
            provider.export.package
        ));
    }
    Ok(())
}

#[cfg(not(feature = "cli-hash"))]
fn verify_provider_source(_: &Provider, _: &Path) -> Result<(), String> {
    Err("provider source verification requires the cli-hash feature".into())
}

/// Custom Cargo entry points must be covered by provider_source_hash.
fn check_provider_entries(manifest: &toml::Table) -> Result<(), String> {
    for (section, key) in [("lib", "path"), ("package", "build")] {
        let Some(entry) = manifest
            .get(section)
            .and_then(|v| v.get(key))
            .and_then(toml::Value::as_str)
        else {
            continue;
        };
        let path = Path::new(entry);
        if key == "build" && path == Path::new("build.rs") {
            continue;
        }
        if !path.starts_with("src")
            || path
                .components()
                .any(|c| c == std::path::Component::ParentDir)
        {
            return Err(format!("{section}.{key} outside pinned provider source"));
        }
    }
    Ok(())
}

/// Cargo adds an implicit feature for each optional dependency unless the
/// manifest uses `dep:name` to keep that dependency private.
fn provider_features(
    manifest: &toml::Table,
    flags: &[(&str, bool)],
) -> Result<toml::Value, String> {
    let features = manifest.get("features").and_then(toml::Value::as_table);
    let mut declared = std::collections::BTreeSet::new();
    let mut private = std::collections::BTreeSet::new();
    for (name, entries) in features.into_iter().flatten() {
        declared.insert(name.as_str());
        for entry in entries.as_array().into_iter().flatten() {
            if let Some(dep) = entry.as_str().and_then(|s| s.strip_prefix("dep:")) {
                private.insert(dep);
            }
        }
    }
    let targets = manifest.get("target").and_then(toml::Value::as_table);
    for scope in std::iter::once(manifest).chain(
        targets
            .into_iter()
            .flat_map(|t| t.values())
            .filter_map(toml::Value::as_table),
    ) {
        for key in ["dependencies", "build-dependencies", "build_dependencies"] {
            let deps = scope.get(key).and_then(toml::Value::as_table);
            for (name, dep) in deps.into_iter().flatten() {
                if dep.get("optional").and_then(toml::Value::as_bool) == Some(true)
                    && !private.contains(name.as_str())
                {
                    declared.insert(name);
                }
            }
        }
    }
    if flags.len() != declared.len() || flags.iter().any(|(name, _)| !declared.remove(name)) {
        return Err("provider must export its complete Cargo feature list".into());
    }
    Ok(toml::Value::Array(
        flags
            .iter()
            .filter(|(_, enabled)| *enabled)
            .map(|(name, _)| toml::Value::String((*name).into()))
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_provider_entries_must_be_pinned() {
        for path in ["build/main.rs", "src/../other.rs", "/other.rs"] {
            for key in ["package.build", "lib.path"] {
                let manifest = format!("{key} = '{path}'").parse().unwrap();
                assert!(check_provider_entries(&manifest).is_err());
            }
        }
        for build in ["'build.rs'", "'src/build.rs'", "false"] {
            let manifest = format!("package.build = {build}\nlib.path = 'src/custom.rs'")
                .parse()
                .unwrap();
            check_provider_entries(&manifest).unwrap();
        }
    }

    #[test]
    fn generated_features_include_defaults_and_implicit_optional_dependencies() {
        let manifest = r#"
            [features]
            default = ["dep:hidden"]
            [dependencies]
            hidden = { version = "1", optional = true }
            [target.'cfg(unix)'.dependencies]
            extra = { version = "1", optional = true }
        "#
        .parse()
        .unwrap();
        let flags = [("default", false), ("extra", true)];
        assert_eq!(
            provider_features(&manifest, &flags).unwrap().to_string(),
            r#"["extra"]"#
        );
        assert!(provider_features(&manifest, &flags[..1]).is_err());
        assert!(provider_features(&manifest, &[flags[0], flags[0]]).is_err());
        assert!(provider_features(&manifest, &[flags[0], ("hidden", true)]).is_err());
    }
}
