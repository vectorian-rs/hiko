//! `hiko build-vm`: generate a Rust crate whose binary bakes in one run
//! config and, when sealed (#59), the exact locked modules and program.

use std::fs;
use std::path::{Path, PathBuf};

use hiko_vm::config::{GeneratedProgram, RunConfig};
use hiko_vm::extension::reserved_package;

use crate::{Host, fail, policy::load_run_config};
use cargo::cargo_toml;
use seal::{collect_sealed, write_sealed};

mod cargo;
mod providers;
mod seal;
#[cfg(test)]
mod tests;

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
    if sealing {
        let project = out_dir.join("sealed/project");
        match fs::symlink_metadata(&project) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cannot inspect '{}': {e}", project.display())),
            Ok(_) => {
                return Err(format!(
                    "'{}' already exists; use a fresh output directory",
                    project.display()
                ));
            }
        }
    }
    let sealed = sealing
        .then(|| collect_sealed(options, &selected, host))
        .transpose()?;
    // Generated runners use builtin-all even on reduced generator builds.
    write(
        &out_dir.join("LICENSE.pfds"),
        include_str!("../LICENSE.pfds"),
    )?;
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
