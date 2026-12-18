use std::path::{Path, PathBuf};

use hiko_common::blake3_hex;

use super::CompileError;

pub(super) fn default_module_cache_dir() -> Result<PathBuf, CompileError> {
    if let Ok(home) = std::env::var("HOME") {
        return Ok(PathBuf::from(home).join(".hiko").join("lib-cache"));
    }
    Err(CompileError::codegen(
        "cannot determine module cache directory; HOME is not set",
    ))
}

/// The module cache of the project whose manifest is `manifest_path`: its
/// `[defaults] lib_cache`, relative to the manifest, else
/// `$HOME/.hiko/lib-cache`. An embedder's `ModuleLoaderOptions::cache_dir`
/// overrides both; `hiko install` has none.
pub fn project_module_cache_dir(
    manifest_path: &Path,
    lib_cache: Option<&str>,
) -> Result<PathBuf, CompileError> {
    match lib_cache {
        Some(dir) => Ok(manifest_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(dir)),
        None => default_module_cache_dir(),
    }
}

/// The cache file for the module at `module_url` with BLAKE3 `hash` (hex,
/// without the `blake3:` prefix).
pub fn module_cache_path(cache_dir: &Path, module_url: &str, hash: &str) -> PathBuf {
    let url_hash = blake3_hex(module_url.as_bytes());
    cache_dir.join(format!("{url_hash}-{hash}.hml"))
}

/// Store `source`, already checked against `hash`, as the cached copy of
/// the module at `module_url`.
pub fn store_cached_module(
    cache_dir: &Path,
    module_url: &str,
    hash: &str,
    source: &str,
) -> Result<PathBuf, CompileError> {
    std::fs::create_dir_all(cache_dir).map_err(|e| {
        CompileError::codegen(format!(
            "cannot create module cache '{}': {e}",
            cache_dir.display()
        ))
    })?;
    let cache_path = module_cache_path(cache_dir, module_url, hash);
    write_verified_cache_file(&cache_path, source.as_bytes())?;
    Ok(cache_path)
}

fn write_verified_cache_file(cache_path: &Path, bytes: &[u8]) -> Result<(), CompileError> {
    let file_name = cache_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("module-cache.hml");
    let tmp_path = cache_path.with_file_name(format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&tmp_path, bytes).map_err(|e| {
        CompileError::codegen(format!(
            "cannot write cached module '{}': {e}",
            tmp_path.display()
        ))
    })?;
    if let Err(err) = std::fs::rename(&tmp_path, cache_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(CompileError::codegen(format!(
            "cannot write cached module '{}': {err}",
            cache_path.display()
        )));
    }
    Ok(())
}
