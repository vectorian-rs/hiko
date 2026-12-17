//! `hiko build-vm`: generate a Rust crate whose binary bakes in one run
//! config and, when sealed (#59), the exact locked modules and program.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use hiko_compile::compiler::LockedModuleSource;
#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
use hiko_compile::compiler::{
    CompileError, Compiler, EmbeddedModule, EmbeddedSources, ModuleLoaderOptions, codegen_message,
    resolve_directory_of, source_location,
};
#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
use hiko_syntax::{lexer::Lexer, parser::Parser};
use hiko_vm::config::{GeneratedProgram, RunConfig};
use hiko_vm::extension::{Extension, reserved_package};

use crate::{Host, Provider, fail, policy::load_run_config};

pub const USAGE: &str = "Usage: hiko build-vm <config.toml> [--lock <hiko.lock.toml>] [--script <entry.hml>] [--hiko-path <repo>] [--out <dir>]";

#[derive(Debug, Default, PartialEq)]
pub struct BuildVmOptions {
    pub config_path: String,
    /// Embed every locked library module. Linked providers supply their own modules.
    pub lock: Option<PathBuf>,
    /// Embed the entry script. The binary runs only that script.
    pub script: Option<PathBuf>,
    /// Depend on the hiko crates in this checkout instead of crates.io.
    pub hiko_path: Option<PathBuf>,
    pub out_dir: Option<PathBuf>,
    /// Where `--lock` reads verified local modules before the installed cache
    /// (`ModuleLoaderOptions`); tests point these at the repository.
    pub local_package_root: Option<PathBuf>,
    pub cache_dir: Option<PathBuf>,
}

pub fn parse_args(args: &[String]) -> Result<BuildVmOptions, String> {
    let mut options = BuildVmOptions::default();
    let mut config = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let mut value = |flag: &str| {
            iter.next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("{flag} needs a value\n{USAGE}"))
        };
        match arg.as_str() {
            "--lock" => options.lock = Some(value("--lock")?),
            "--script" => options.script = Some(value("--script")?),
            "--hiko-path" => options.hiko_path = Some(value("--hiko-path")?),
            "--out" => options.out_dir = Some(value("--out")?),
            flag if flag.starts_with("--") => return Err(format!("unknown flag {flag}\n{USAGE}")),
            path if config.is_none() => config = Some(path.to_string()),
            extra => return Err(format!("unexpected argument {extra}\n{USAGE}")),
        }
    }
    options.config_path = config.ok_or_else(|| USAGE.to_string())?;
    Ok(options)
}

/// What a sealed artifact embeds.
#[derive(Debug, Default)]
struct Sealed {
    modules: Vec<LockedModuleSource>,
    script: Option<String>,
}

/// Generate the crate. Returns its directory.
///
/// Use the same selection and table checks for both generation modes.
pub fn generate(
    options: &BuildVmOptions,
    config: &RunConfig,
    host: &Host,
) -> Result<PathBuf, String> {
    let selection = host.registry.select(config)?;
    let selected = selection.extensions();
    let extensions: Vec<_> = selected
        .iter()
        .map(|extension| {
            host.providers
                .iter()
                .find(|p| p.export.extension.name == extension.name)
                .expect("linked extensions come from the provider catalog")
        })
        .collect();
    let sealing = options.lock.is_some() || options.script.is_some();
    let program = if sealing {
        GeneratedProgram::Sealed {
            script: options.script.is_some(),
        }
    } else {
        GeneratedProgram::ScriptArgument
    };
    let main = selection.to_rust_source(program)?;
    let out_dir = match &options.out_dir {
        Some(dir) => dir.clone(),
        None => {
            let stem = Path::new(&options.config_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("custom")
                .replace('.', "-");
            PathBuf::from(format!("hiko-vm-{stem}"))
        }
    };
    let name = package_name(&out_dir);
    if !sealing && SEALED_FILES.iter().any(|f| out_dir.join(f).exists()) {
        return Err(format!(
            "'{}' holds a sealed build (build.rs, src/embedded.rs, sealed/); generate an unsealed one into a new directory",
            out_dir.display()
        ));
    }

    let manifest = cargo_toml(&name, options.hiko_path.as_deref(), sealing, &extensions)?;
    let sealed = sealing
        .then(|| collect_sealed(options, &selected, host))
        .transpose()?;
    write(&out_dir.join("src/main.rs"), &main)?;
    if let Some(sealed) = &sealed {
        write_sealed(&out_dir, sealed)?;
    }
    write(&out_dir.join("Cargo.toml"), &manifest)?;
    Ok(out_dir)
}

/// Files only a sealed build has. An unsealed build into the same directory
/// would leave them behind, and `build.rs` would then fail.
const SEALED_FILES: &[&str] = &["build.rs", "src/embedded.rs", "sealed"];

/// A Cargo package name from the output directory: ASCII letters, digits,
/// `-` and `_`, starting with a letter.
pub fn package_name(out_dir: &Path) -> String {
    let base = std::fs::canonicalize(out_dir)
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .or_else(|| {
            out_dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    let name: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim_end_matches('-').to_string();
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) || reserved_package(&name) {
        return format!("hiko-vm-{name}").trim_end_matches('-').to_string();
    }
    name
}

/// Sealing reads every locked module through the verified loader and
/// compiles the program against embedded sources.
#[cfg(not(all(feature = "loader-integrity-blake3", feature = "loader-embedded")))]
fn collect_sealed(
    _options: &BuildVmOptions,
    _extensions: &[&'static Extension],
    _host: &Host,
) -> Result<Sealed, String> {
    Err("--lock and --script need a hiko built with cargo features loader-integrity-blake3 and loader-embedded".into())
}

#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
fn collect_sealed(
    options: &BuildVmOptions,
    extensions: &[&'static Extension],
    host: &Host,
) -> Result<Sealed, String> {
    // Resolve --lock once; the check and the loader then see one project.
    let lock = match &options.lock {
        Some(lock) => {
            if lock.file_name().is_none() {
                return Err("--lock must name a lockfile, not a directory".to_string());
            }
            let unresolved = |e| format!("cannot resolve --lock '{}': {e}", lock.display());
            let entry = resolve_directory_of(lock).map_err(unresolved)?;
            let real = fs::canonicalize(&entry).map_err(unresolved)?;
            let used = Compiler::project_lockfile_path(&entry).map_err(codegen_message)?;
            if fs::canonicalize(&used).ok().as_ref() != Some(&real) {
                return Err(format!(
                    "--lock '{}' is not the lockfile its project uses ('{}'); named imports resolve through the project's hiko.toml",
                    real.display(),
                    used.display()
                ));
            }
            Some(entry)
        }
        None => None,
    };
    let modules = match &lock {
        Some(lock) => Compiler::locked_module_sources(
            lock,
            ModuleLoaderOptions {
                local_package_root: options.local_package_root.clone(),
                cache_dir: options.cache_dir.clone(),
                bundled: host.bundled.clone(),
                ..ModuleLoaderOptions::default()
            },
        )
        .map_err(|e| {
            format!(
                "cannot read the locked modules of '{}': {}",
                lock.display(),
                codegen_message(e)
            )
        })?,
        None => Vec::new(),
    };
    let script = match &options.script {
        Some(path) => {
            let source = fs::read_to_string(path)
                .map_err(|e| format!("cannot read '{}': {e}", path.display()))?;
            crate::policy::check_script_project(path)?;
            Some(source)
        }
        None => None,
    };
    let sealed = Sealed { modules, script };
    check_sealed_program(&sealed, extensions)?;
    Ok(sealed)
}

/// Compile the embedded program once, now, against exactly the embedded
/// sources, so a missing module or file fails `build-vm` instead of the
/// artifact.
#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
fn check_sealed_program(sealed: &Sealed, extensions: &[&'static Extension]) -> Result<(), String> {
    // Validate embedded/extension namespaces even for an unsealed entry.
    let source = sealed.script.as_deref().unwrap_or("");
    let leak = |s: &str| -> &'static str { Box::leak(s.to_string().into_boxed_str()) };
    let modules: Vec<EmbeddedModule> = sealed
        .modules
        .iter()
        .map(|m| {
            let (_, version, base_url) = m.owner.locked_identity().ok_or_else(|| {
                format!("sealed module {} has no locked provenance", m.import_name)
            })?;
            Ok(EmbeddedModule {
                import_name: leak(&m.import_name),
                version: leak(version),
                base_url: leak(base_url),
                dependencies: Box::leak(
                    m.dependencies
                        .iter()
                        .map(|name| leak(name))
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                ),
                blake3: leak(&m.blake3),
                source: leak(&m.source),
            })
        })
        .collect::<Result<_, String>>()?;
    let embedded: &'static EmbeddedSources = Box::leak(Box::new(EmbeddedSources {
        modules: Box::leak(modules.into_boxed_slice()),
    }));
    // Imported sources share file id 0. Only locate errors in this script.
    const ENTRY_FILE: u32 = 1;
    let tokens = Lexer::new(source, ENTRY_FILE)
        .tokenize()
        .map_err(|e| format!("the script does not lex: {}", e.message))?;
    let program = Parser::new(tokens)
        .parse_program()
        .map_err(|e| format!("the script does not parse: {}", e.message))?;
    let options = ModuleLoaderOptions {
        embedded: Some(embedded),
        extensions: Extension::compile_surface(extensions),
        ..ModuleLoaderOptions::default()
    };
    Compiler::compile_embedded(program, options)
        .map(|_| ())
        .map_err(|e| {
            let message = match e {
                CompileError::Codegen(message) => message,
                CompileError::Type(error) => {
                    let start = error.span.start as usize;
                    if error.span.file_id == ENTRY_FILE && source.is_char_boundary(start) {
                        let (line, column) = source_location(source, start);
                        format!("{line}:{column}: {}", error.message)
                    } else {
                        error.message
                    }
                }
            };
            format!("the script does not compile with only the embedded sources: {message}")
        })
}

/// `src/embedded.rs`, the sources under `sealed/`, and `build.rs`, which
/// refuses to build if the script or a module no longer matches its pin.
fn write_sealed(out_dir: &Path, sealed: &Sealed) -> Result<(), String> {
    let mut rs = String::new();
    rs.push_str("//! Sources sealed into this artifact by `hiko build-vm` (generated).\n//!\n");
    rs.push_str("//! Library imports resolve only from these modules; each is checked\n");
    rs.push_str("//! against its lockfile hash by `build.rs` and again when imported.\n//!\n");
    if sealed.modules.is_empty() {
        rs.push_str("//! Modules: none.\n");
    } else {
        rs.push_str("//! | Module | Lockfile hash |\n//! |---|---|\n");
        for m in &sealed.modules {
            writeln!(rs, "//! | `{}` | `{}` |", m.import_name, m.blake3).unwrap();
        }
    }
    if sealed.script.is_some() {
        rs.push_str(
            "//!\n//! Program: `sealed/main.hml`, which the binary runs and nothing else.\n",
        );
    }
    rs.push_str("\nuse hiko_compile::compiler::EmbeddedSources;\n\n");
    if let Some(source) = &sealed.script {
        write(&out_dir.join("sealed/main.hml"), source)?;
        rs.push_str("pub static SCRIPT: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/sealed/main.hml\"));\n\n");
    }
    rs.push_str("pub static SOURCES: EmbeddedSources = EmbeddedSources {\n    modules: &[\n");
    // Modules are stored by index: import names that differ only in case
    // would collide on a case-insensitive file system.
    for (i, m) in sealed.modules.iter().enumerate() {
        let file = format!("sealed/modules/{i}.hml");
        write(&out_dir.join(&file), &m.source)?;
        let (_, version, base_url) = m
            .owner
            .locked_identity()
            .ok_or_else(|| format!("sealed module {} has no locked provenance", m.import_name))?;
        writeln!(
            rs,
            "        hiko_compile::compiler::EmbeddedModule {{ import_name: {:?}, version: {:?}, base_url: {:?}, dependencies: &{:?}, blake3: {:?}, source: include_str!(concat!(env!(\"OUT_DIR\"), \"/{file}\")) }},",
            m.import_name, version, base_url, m.dependencies, m.blake3
        )
        .unwrap();
    }
    rs.push_str("    ],\n};\n");
    write(&out_dir.join("src/embedded.rs"), &rs)?;

    let mut build = String::new();
    build.push_str("// Generated by `hiko build-vm`: verify all sealed sources.\n");
    build.push_str("fn main() {\n    let sources: &[(&str, &str)] = &[\n");
    #[cfg(feature = "loader-integrity-blake3")]
    if let Some(script) = &sealed.script {
        let digest = hiko_common::blake3_hex(script.as_bytes());
        writeln!(build, "        (\"sealed/main.hml\", {digest:?}),").unwrap();
    }
    for (i, m) in sealed.modules.iter().enumerate() {
        writeln!(
            build,
            "        (\"sealed/modules/{i}.hml\", {:?}), // {}",
            m.digest, m.import_name
        )
        .unwrap();
    }
    build.push_str("    ];\n");
    // Embed the bytes we checked, not a second read of mutable inputs.
    build.push_str(
        "    let out = std::path::PathBuf::from(std::env::var_os(\"OUT_DIR\").unwrap());\n",
    );
    build.push_str("    std::fs::create_dir_all(out.join(\"sealed/modules\")).unwrap();\n");
    build.push_str("    for (path, expected) in sources {\n");
    build.push_str("        println!(\"cargo:rerun-if-changed={path}\");\n");
    build.push_str("        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!(\"cannot read {path}: {e}\"));\n");
    build.push_str("        let actual = blake3::hash(&bytes).to_hex();\n");
    build.push_str("        if actual.as_str() != *expected {\n");
    build.push_str("            panic!(\"{path} does not match its sealed hash: expected {expected}, got {actual}\");\n");
    build.push_str("        }\n        std::fs::write(out.join(path), bytes).unwrap();\n");
    build.push_str("    }\n}\n");
    write(&out_dir.join("build.rs"), &build)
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

fn dependency_path(dir: &Path) -> Result<toml::Value, String> {
    let path = dir
        .to_str()
        .ok_or("Cargo dependency path must be valid UTF-8")?;
    Ok(toml::Value::String(path.into()))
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

fn cargo_toml(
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
        verify_provider_source(provider, &dir)?;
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
        let features = provider_features(&package, provider.export.features)
            .map_err(|e| format!("{krate}: {e}"))?;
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

fn write(path: &Path, contents: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create '{}': {e}", parent.display()))?;
    }
    fs::write(path, contents).map_err(|e| format!("cannot write '{}': {e}", path.display()))
}

pub(super) fn command(host: &Host, options: &BuildVmOptions) {
    let config = load_run_config(Path::new(&options.config_path), "run config");
    let out_dir = generate(options, &config, host).unwrap_or_else(fail);
    let name = package_name(&out_dir);
    let binary = if out_dir.is_absolute() {
        format!("{}/target/release/{name}", out_dir.display())
    } else {
        format!("./{}/target/release/{name}", out_dir.display())
    };
    let out_dir = out_dir.display();

    println!("Generated custom VM project: {out_dir}/");
    if options.lock.is_some() || options.script.is_some() {
        println!(
            "Sealed: library imports resolve only from the sources in {out_dir}/src/embedded.rs"
        );
    }
    println!();
    println!("To build:");
    println!("  cd {out_dir} && cargo build --release");
    println!();
    if options.script.is_some() {
        println!("To run its program:");
        println!("  {binary}");
    } else if config.entry.is_some() {
        println!("To run a script:");
        println!("  {binary}");
        println!("  {binary} other-script.hml");
    } else {
        println!("To run a script:");
        println!("  {binary} script.hml");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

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

    fn repo() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "hiko-build-vm-{name}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    /// A script that imports a locked module and uses a local file.
    fn script_project(dir: &Path) -> PathBuf {
        write(
            &dir.join("main.hml"),
            "import Std.Option (type Option)\nimport Std.Stdio\nval value : Option(Int) = Option.Some 1\nval _ = Stdio.println (if Option.is_some value then \"sealed: some\" else \"sealed: none\")\n",
        )
        .unwrap();
        dir.join("main.hml")
    }

    fn config() -> RunConfig {
        RunConfig::from_toml("[capabilities.stdio.println]\nenabled = true\n").unwrap()
    }

    /// The file under `sealed/modules/` that holds `import_name`, from the
    /// generated `src/embedded.rs`.
    #[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    fn module_file(out: &Path, import_name: &str) -> PathBuf {
        let embedded = read(out.join("src/embedded.rs"));
        let line = embedded
            .lines()
            .find(|l| l.contains(&format!("import_name: \"{import_name}\"")))
            .unwrap_or_else(|| panic!("{import_name} is not embedded"));
        let start = line.find("/sealed/modules/").unwrap() + 1;
        let end = line[start..].find('"').unwrap() + start;
        out.join(&line[start..end])
    }

    #[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    fn read(path: PathBuf) -> String {
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[test]
    fn parse_args_reads_flags_in_any_order() {
        let args: Vec<String> = ["--script", "a.hml", "run.toml", "--lock", "hiko.lock.toml"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let options = parse_args(&args).unwrap();
        assert_eq!(options.config_path, "run.toml");
        assert_eq!(options.script, Some(PathBuf::from("a.hml")));
        assert_eq!(options.lock, Some(PathBuf::from("hiko.lock.toml")));
        assert!(parse_args(&["--lock".to_string()]).is_err());
        assert!(parse_args(&["a".to_string(), "b".to_string()]).is_err());
    }

    /// Options that seal the modules of `lock`, read from the repository.
    #[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    fn sealing(lock: PathBuf, out_dir: PathBuf) -> BuildVmOptions {
        BuildVmOptions {
            config_path: "run.toml".into(),
            lock: Some(lock),
            script: None,
            hiko_path: Some(repo()),
            out_dir: Some(out_dir),
            local_package_root: Some(repo().join("libraries")),
            cache_dir: Some(temp_dir("cache")),
        }
    }

    #[cfg(all(unix, feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    #[test]
    fn a_lock_linked_into_a_nested_project_seals_its_own_project() {
        let dir = temp_dir("lock-link");
        write(&dir.join("hiko.toml"), "").unwrap();
        write(
            &dir.join("nested/hiko.toml"),
            "[defaults]\nlockfile = \"other.lock\"\n",
        )
        .unwrap();
        write(&dir.join("nested/other.lock"), "schema_version = 1\n").unwrap();
        fs::copy(repo().join("hiko.lock.toml"), dir.join("nested/real.lock")).unwrap();
        std::os::unix::fs::symlink("nested/real.lock", dir.join("hiko.lock.toml")).unwrap();

        let options = sealing(dir.join("hiko.lock.toml"), dir.join("out"));
        let out = generate(&options, &config(), &Host::default()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            read(module_file(&out, "Std.Option")),
            read(repo().join("libraries/Std-v0.1.0/modules/Option.hml"))
        );
    }

    #[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    #[test]
    fn a_lock_reached_through_dot_dot_belongs_to_the_directory_it_is_in() {
        let dir = temp_dir("lock-parent");
        write(
            &dir.join("hiko.toml"),
            "[defaults]\nlockfile = \"sub/l.toml\"\n",
        )
        .unwrap();
        fs::create_dir_all(dir.join("sub/deep")).unwrap();
        fs::copy(repo().join("hiko.lock.toml"), dir.join("sub/l.toml")).unwrap();
        write(&dir.join("sub/deep/hiko.toml"), "").unwrap();
        write(&dir.join("sub/deep/hiko.lock.toml"), "schema_version = 1\n").unwrap();

        let options = sealing(dir.join("sub/deep/../l.toml"), dir.join("out"));
        let out = generate(&options, &config(), &Host::default()).unwrap_or_else(|e| panic!("{e}"));
        assert!(module_file(&out, "Std.Option").is_file());
    }

    #[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    #[test]
    fn sealed_script_artifact_embeds_modules_files_and_hashes() {
        let dir = temp_dir("sealed");
        let options = BuildVmOptions {
            config_path: "run.toml".into(),
            lock: Some(repo().join("hiko.lock.toml")),
            script: Some(script_project(&dir)),
            hiko_path: Some(repo()),
            out_dir: Some(dir.join("hiko-vm-sealed")),
            local_package_root: Some(repo().join("libraries")),
            cache_dir: Some(temp_dir("cache")),
        };
        let out = generate(&options, &config(), &Host::default()).unwrap_or_else(|e| panic!("{e}"));

        let main = read(out.join("src/main.rs"));
        assert!(main.contains("mod embedded;"));
        assert!(main.contains("takes no arguments"));
        assert!(main.contains("Compiler::compile_embedded(program, options)"));
        assert!(
            !main.contains("read_to_string"),
            "the program is not read from disk"
        );

        let embedded = read(out.join("src/embedded.rs"));
        let lock: toml::Table = read(repo().join("hiko.lock.toml")).parse().unwrap();
        let option_hash = lock["packages"]["Std"]["modules"]["Option"]
            .as_str()
            .unwrap();
        assert!(embedded.contains(&format!("| `Std.Option` | `{option_hash}` |")));
        assert!(embedded.contains("version: \"0.1.0\""));
        assert!(embedded.contains("base_url: \"http://127.0.0.1:8000/Std-v0.1.0\""));
        assert!(embedded.contains("dependencies: &[\"Aws\", \"Std\"]"));
        assert_eq!(
            read(module_file(&out, "Std.Option")),
            read(repo().join("libraries/Std-v0.1.0/modules/Option.hml"))
        );

        let build = read(out.join("build.rs"));
        let file = module_file(&out, "Std.Option");
        let file = file
            .strip_prefix(&out)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(
            build.contains(&format!(
                "(\"{file}\", \"{}\"",
                option_hash.strip_prefix("blake3:").unwrap()
            )),
            "{build}"
        );

        let cargo = read(out.join("Cargo.toml"));
        assert!(cargo.contains(
            "default-features = false, features = [\"builtin-all\", \"loader-embedded\"]"
        ));
        assert!(cargo.contains("path = "));
    }

    #[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    #[test]
    fn sealing_keeps_package_identity_and_dependencies() {
        use hiko_compile::package::{
            ModuleCatalog, ModuleSources, PackageDefinition, PackageOwner, PinnedSource,
        };
        let options = BuildVmOptions {
            lock: Some(repo().join("hiko.lock.toml")),
            local_package_root: Some(repo().join("libraries")),
            cache_dir: Some(temp_dir("catalog-cache").join("not-created")),
            ..BuildVmOptions::default()
        };
        let sealed = collect_sealed(&options, &[], &Host::default()).unwrap();
        let owner = sealed
            .modules
            .iter()
            .find(|m| m.import_name == "Std.Option")
            .unwrap()
            .owner
            .clone();
        assert_eq!(owner.name(), "Std");
        assert_ne!(owner, PackageOwner::project(&repo()).unwrap());
        let modules: Vec<_> = sealed.modules.iter().filter(|m| m.owner == owner).collect();
        let hashes = modules
            .iter()
            .map(|m| {
                (
                    m.import_name.strip_prefix("Std.").unwrap().to_string(),
                    m.blake3.clone(),
                )
            })
            .collect();
        let sources = modules
            .iter()
            .map(|m| {
                (
                    m.import_name.strip_prefix("Std.").unwrap().to_string(),
                    m.source.clone(),
                )
            })
            .collect();
        let catalog = ModuleCatalog::new(vec![PackageDefinition {
            owner: owner.clone(),
            dependencies: Default::default(),
            sources: ModuleSources::Pinned {
                hashes,
                source: PinnedSource::Embedded(sources),
            },
        }])
        .unwrap();
        let module = catalog.resolve(Some(&owner), "Proj.Option").unwrap();
        assert_eq!(module.identity().owner(), &owner);
        assert_eq!(
            module.read_source().unwrap(),
            read(repo().join("libraries/Std-v0.1.0/modules/Option.hml"))
        );
        assert!(!options.cache_dir.unwrap().exists());
    }

    #[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    #[test]
    fn sealed_script_must_compile_with_only_the_embedded_sources() {
        let dir = temp_dir("missing-module");
        // No --lock: Std.Option is not embedded, so build-vm refuses.
        let options = BuildVmOptions {
            config_path: "run.toml".into(),
            script: Some(script_project(&dir)),
            out_dir: Some(dir.join("out")),
            local_package_root: Some(repo().join("libraries")),
            cache_dir: Some(temp_dir("cache")),
            ..BuildVmOptions::default()
        };
        let err = generate(&options, &config(), &Host::default())
            .expect_err("Std.Option is not embedded");
        assert!(err.contains("not embedded in this artifact"), "{err}");
        assert!(!dir.join("out").exists(), "nothing is written on failure");
    }

    #[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    #[test]
    fn builtin_denials_only_locate_the_entry_import() {
        let mut sealed = Sealed {
            modules: vec![],
            script: Some("\n  import __Builtin.String".into()),
        };
        let error = check_sealed_program(&sealed, &[]).unwrap_err();
        assert!(
            error.contains(": 2:3: `entry module` cannot import"),
            "{error}"
        );
        sealed.script = Some("\nval _ = (\"é\", 1 + true)".into());
        let error = check_sealed_program(&sealed, &[]).unwrap_err();
        assert!(error.contains(": 2:15: type mismatch"), "{error}");
        sealed.script = Some("import Other.Bad".into());
        // Include a nested type error whose offset would fit in the entry.
        for (source, digest, expected) in [
            (
                "\n  import __Builtin.String",
                "57ce04857180fa6344dbfca67083a119783b6ff3e8c34fda7835322457deff51",
                "`Other.Bad` cannot import",
            ),
            (
                "val x = 1 + true",
                "69714c850801c37e696cc8fcd0b0540dd01e6c58a99ef91f29849fa0f1014755",
                "type mismatch",
            ),
        ] {
            sealed.modules = vec![LockedModuleSource {
                owner: hiko_compile::package::PackageOwner::locked(
                    "Other",
                    "1.0.0",
                    "https://example.test/Other-v1.0.0",
                ),
                dependencies: Default::default(),
                import_name: "Other.Bad".into(),
                blake3: format!("blake3:{digest}"),
                digest: digest.into(),
                source: source.into(),
            }];
            let error = check_sealed_program(&sealed, &[]).unwrap_err();
            assert!(
                error.contains(&format!("embedded sources: {expected}")),
                "{error}"
            );
        }
    }

    #[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    #[test]
    #[ignore = "builds the generated script-argument binary"]
    fn generated_script_argument_binary_rejects_internal_imports() {
        let dir = temp_dir("script-arg");
        let options = sealing(repo().join("hiko.lock.toml"), dir.join("script-arg"));
        let out = generate(&options, &config(), &Host::default()).unwrap();
        assert!(
            std::process::Command::new(env!("CARGO"))
                .args(["build", "--quiet"])
                .current_dir(&out)
                .status()
                .unwrap()
                .success()
        );
        let script = dir.join("entry.hml");
        write(&script, "import __Builtin.String").unwrap();
        let run = std::process::Command::new(out.join("target/debug/script-arg"))
            .arg(script)
            .output()
            .unwrap();
        assert!(!run.status.success());
        let message = String::from_utf8_lossy(&run.stderr);
        assert!(
            message.contains("cannot import `__Builtin.String`"),
            "{message}"
        );
    }

    #[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    #[test]
    fn lock_only_artifact_reads_scripts_but_embeds_modules() {
        let dir = temp_dir("lock-only");
        let options = BuildVmOptions {
            config_path: "run.toml".into(),
            lock: Some(repo().join("hiko.lock.toml")),
            out_dir: Some(dir.join("out")),
            local_package_root: Some(repo().join("libraries")),
            cache_dir: Some(temp_dir("cache")),
            ..BuildVmOptions::default()
        };
        let out = generate(&options, &config(), &Host::default()).unwrap_or_else(|e| panic!("{e}"));
        let main = read(out.join("src/main.rs"));
        assert!(main.contains("compile_file_with_options"));
        assert!(main.contains("embedded: Some(&embedded::SOURCES)"));
        assert!(
            !read(out.join("src/embedded.rs")).contains("files"),
            "sealed sources hold only modules"
        );
    }

    #[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    #[test]
    fn lock_must_be_the_projects_lockfile() {
        let dir = temp_dir("other-lock");
        let other = dir.join("release.lock.toml");
        fs::copy(repo().join("hiko.lock.toml"), &other).unwrap();
        fs::copy(repo().join("hiko.toml"), dir.join("hiko.toml")).unwrap();
        // The project's own lockfile, which hiko.toml names.
        fs::copy(repo().join("hiko.lock.toml"), dir.join("hiko.lock.toml")).unwrap();
        let options = BuildVmOptions {
            config_path: "run.toml".into(),
            lock: Some(other),
            out_dir: Some(dir.join("out")),
            local_package_root: Some(repo().join("libraries")),
            cache_dir: Some(temp_dir("cache")),
            ..BuildVmOptions::default()
        };
        let err = generate(&options, &config(), &Host::default())
            .expect_err("release.lock.toml is not used");
        assert!(
            err.contains("is not the lockfile its project uses"),
            "{err}"
        );
    }

    #[test]
    fn unsealed_build_refuses_a_directory_with_a_sealed_one() {
        let dir = temp_dir("stale");
        let out = dir.join("out");
        write(&out.join("build.rs"), "fn main() {}").unwrap();
        let options = BuildVmOptions {
            config_path: "run.toml".into(),
            out_dir: Some(out),
            ..BuildVmOptions::default()
        };
        let err = generate(&options, &config(), &Host::default()).expect_err("stale build.rs");
        assert!(err.contains("holds a sealed build"), "{err}");
    }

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

    #[test]
    fn package_names_are_valid_cargo_names() {
        assert_eq!(package_name(Path::new("hiko-vm-reader")), "hiko-vm-reader");
        assert_eq!(package_name(Path::new("vm.sealed")), "vm-sealed");
        assert_eq!(package_name(Path::new("my vm")), "my-vm");
        assert_eq!(package_name(Path::new("1st")), "hiko-vm-1st");
        assert!(!package_name(Path::new(".")).is_empty());
        assert_eq!(package_name(Path::new("build")), "hiko-vm-build");
        assert_eq!(package_name(Path::new("self")), "hiko-vm-self");
    }

    #[test]
    fn unknown_extensions_are_refused() {
        let config = RunConfig::from_toml("[extensions.nope]\n").unwrap();
        let options = BuildVmOptions {
            config_path: "run.toml".into(),
            out_dir: Some(temp_dir("unknown-ext").join("out")),
            local_package_root: Some(repo().join("libraries")),
            cache_dir: Some(temp_dir("cache")),
            ..BuildVmOptions::default()
        };
        let err =
            generate(&options, &config, &Host::default()).expect_err("nope is not an extension");
        assert!(
            err.contains("extension 'nope' is not in this build"),
            "{err}"
        );
    }

    #[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
    /// Builds the generated crate with cargo (about a minute):
    /// `cargo test -p hiko-cli build_vm -- --ignored`.
    #[test]
    #[ignore]
    fn sealed_artifact_builds_runs_and_refuses_tampering() {
        let dir = temp_dir("e2e");
        let options = BuildVmOptions {
            config_path: "run.toml".into(),
            lock: Some(repo().join("hiko.lock.toml")),
            script: Some(script_project(&dir)),
            hiko_path: Some(repo()),
            out_dir: Some(dir.join("hiko-vm-e2e")),
            local_package_root: Some(repo().join("libraries")),
            cache_dir: Some(temp_dir("cache")),
        };
        let out = generate(&options, &config(), &Host::default()).unwrap_or_else(|e| panic!("{e}"));
        let cargo = || {
            std::process::Command::new(env!("CARGO"))
                .args(["build", "--offline", "--release", "--quiet"])
                .current_dir(&out)
                .output()
                .unwrap()
        };
        // Simulate a change between the build script's verification and rustc.
        let entry = out.join("sealed/main.hml");
        let original = read(entry.clone());
        let build = out.join("build.rs");
        let verifier = read(build.clone());
        let module = module_file(&out, "Std.Option");
        let source = read(module.clone());
        let race = format!(
            r#"{}
            std::fs::write("sealed/main.hml", "val _ = ()").unwrap();
            std::fs::write({:?}, "val _ = ()").unwrap(); }}"#,
            verifier.trim_end().strip_suffix('}').unwrap(),
            module
        );
        fs::write(&build, race).unwrap();
        let built = cargo();
        assert!(built.status.success(), "{built:?}");
        assert_eq!(read(entry.clone()), "val _ = ()");
        assert_eq!(read(module.clone()), "val _ = ()");
        fs::write(module, source).unwrap();
        fs::write(entry, original).unwrap();
        fs::write(build, verifier).unwrap();
        let binary = out.join("target/release/hiko-vm-e2e");
        // An empty HOME: no module cache to fall back on.
        let run = std::process::Command::new(&binary)
            .env("HOME", dir.join("empty-home"))
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&run.stdout), "sealed: some\n");
        let refused = std::process::Command::new(&binary)
            .arg("x.hml")
            .output()
            .unwrap();
        assert_eq!(refused.status.code(), Some(2));

        for file in [out.join("sealed/main.hml"), module_file(&out, "Std.Option")] {
            let original = read(file.clone());
            fs::write(&file, format!("{original}(* tampered *)\n")).unwrap();
            let refused = cargo();
            let error = String::from_utf8_lossy(&refused.stderr);
            let path = file
                .strip_prefix(&out)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            assert!(
                !refused.status.success() && error.contains(&format!("{path} does not match")),
                "{refused:?}"
            );
            fs::write(file, original).unwrap();
        }
    }
}
