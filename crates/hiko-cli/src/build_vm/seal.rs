use std::fmt::Write as _;
#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
use std::fs;
use std::path::Path;

use hiko_compile::compiler::LockedModuleSource;
#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
use hiko_compile::compiler::{
    CompileError, Compiler, EmbeddedModule, EmbeddedSources, ModuleLoaderOptions, codegen_message,
    resolve_directory_of, source_location,
};
#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
use hiko_syntax::{lexer::Lexer, parser::Parser};
use hiko_vm::extension::Extension;

use super::{BuildVmOptions, write};
use crate::Host;

/// What a sealed artifact embeds.
#[derive(Debug, Default)]
pub(super) struct Sealed {
    pub(super) modules: Vec<LockedModuleSource>,
    script: Option<String>,
    #[cfg(feature = "loader-embedded")]
    project: &'static [hiko_compile::compiler::EmbeddedProjectModule],
}

/// Sealing reads every locked module through the verified loader and
/// compiles the program against embedded sources.
#[cfg(not(all(feature = "loader-integrity-blake3", feature = "loader-embedded")))]
pub(super) fn collect_sealed(
    _options: &BuildVmOptions,
    _extensions: &[&'static Extension],
    _host: &Host,
) -> Result<Sealed, String> {
    Err("--lock and --script need a hiko built with cargo features loader-integrity-blake3 and loader-embedded".into())
}

#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
pub(super) fn collect_sealed(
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
    let mut sealed = Sealed {
        modules,
        script,
        project: &[],
    };
    sealed.project = check_sealed_program(&sealed, extensions, options.script.as_deref())?;
    Ok(sealed)
}

/// Capture local imports, then compile again against only the sealed bytes.
/// The second pass uses the same loader as the generated executable.
#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
fn check_sealed_program(
    sealed: &Sealed,
    extensions: &[&'static Extension],
    script_path: Option<&Path>,
) -> Result<&'static [hiko_compile::compiler::EmbeddedProjectModule], String> {
    use hiko_compile::compiler::{EmbeddedProject, EmbeddedProjectModule};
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
    let parse = || {
        let tokens = Lexer::new(source, ENTRY_FILE)
            .tokenize()
            .map_err(|e| format!("the script does not lex: {}", e.message))?;
        Parser::new(tokens)
            .parse_program()
            .map_err(|e| format!("the script does not parse: {}", e.message))
    };
    let options = ModuleLoaderOptions {
        embedded: Some(embedded),
        extensions: Extension::compile_surface(extensions),
        ..ModuleLoaderOptions::default()
    };
    let diagnostic = |e| {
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
    };
    let Some(path) = script_path else {
        Compiler::compile_embedded(parse()?, options).map_err(diagnostic)?;
        return Ok(&[]);
    };
    let records =
        Compiler::project_inventory(parse()?, path, options.clone()).map_err(diagnostic)?;
    // Like the locked table above, this is the static loader input for this CLI invocation.
    let modules = records
        .into_iter()
        .map(|record| EmbeddedProjectModule {
            import_name: Box::leak(record.import_name.into_boxed_str()),
            source: Box::leak(record.source.into_boxed_str()),
            blake3: Box::leak(record.blake3.into_boxed_str()),
        })
        .collect::<Vec<_>>();
    let project = EmbeddedProject {
        modules: Box::leak(modules.into_boxed_slice()),
    };
    Compiler::compile_embedded_script(parse()?, options, &project).map_err(diagnostic)?;
    Ok(project.modules)
}

/// `src/embedded.rs`, the sources under `sealed/`, and `build.rs`, which
/// refuses to build if the script or a module no longer matches its pin.
pub(super) fn write_sealed(out_dir: &Path, sealed: &Sealed) -> Result<(), String> {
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
    #[cfg(feature = "loader-embedded")]
    if sealed.script.is_some() {
        rs.push_str("pub static PROJECT: hiko_compile::compiler::EmbeddedProject = hiko_compile::compiler::EmbeddedProject { modules: &[\n");
        for (i, m) in sealed.project.iter().enumerate() {
            let file = format!("sealed/project/{i}.hml");
            write(&out_dir.join(&file), m.source)?;
            writeln!(rs, "    hiko_compile::compiler::EmbeddedProjectModule {{ import_name: {:?}, blake3: {:?}, source: include_str!(concat!(env!(\"OUT_DIR\"), \"/{file}\")) }},", m.import_name, m.blake3).unwrap();
        }
        rs.push_str("] };\n");
    }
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
    #[cfg(feature = "loader-embedded")]
    for (i, m) in sealed.project.iter().enumerate() {
        writeln!(
            build,
            "        (\"sealed/project/{i}.hml\", {:?}), // {}",
            m.blake3, m.import_name
        )
        .unwrap();
    }
    build.push_str("    ];\n");
    // Embed the bytes we checked, not a second read of mutable inputs.
    build.push_str(
        "    let out = std::path::PathBuf::from(std::env::var_os(\"OUT_DIR\").unwrap());\n",
    );
    build.push_str("    std::fs::create_dir_all(out.join(\"sealed/modules\")).unwrap();\n");
    #[cfg(feature = "loader-embedded")]
    if !sealed.project.is_empty() {
        build.push_str("    std::fs::create_dir_all(out.join(\"sealed/project\")).unwrap();\n");
    }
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

#[cfg(all(test, feature = "loader-integrity-blake3", feature = "loader-embedded"))]
mod tests {
    use super::*;

    #[test]
    fn builtin_denials_only_locate_the_entry_import() {
        let mut sealed = Sealed {
            modules: vec![],
            project: &[],
            script: Some("\n  import __Builtin.String".into()),
        };
        let error = check_sealed_program(&sealed, &[], None).unwrap_err();
        assert!(
            error.contains(": 2:3: `entry module` cannot import"),
            "{error}"
        );
        sealed.script = Some("\nval _ = (\"é\", 1 + true)".into());
        let error = check_sealed_program(&sealed, &[], None).unwrap_err();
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
            let error = check_sealed_program(&sealed, &[], None).unwrap_err();
            assert!(
                error.contains(&format!("embedded sources: {expected}")),
                "{error}"
            );
        }
    }
}
