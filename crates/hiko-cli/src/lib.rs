#[cfg(feature = "cli-hash")]
use std::fs;
use std::{env, process};

#[cfg(feature = "cli-hash")]
use hiko_common::blake3_hex;
use hiko_compile::package::ModuleCatalog;
pub use hiko_vm::extension::NativeHost;
use host::Host;
pub use host::Provider;

mod args;
#[cfg(feature = "cli-hash")]
mod bench;
mod build_vm;
mod check;
mod compile;
mod diagnostics;
mod fmt;
mod host;
mod inspect;
#[cfg(feature = "cli-lock")]
mod install;
#[cfg(feature = "cli-lock")]
mod lock_verify;
mod modules;
mod policy;
mod run;
mod strict;
#[cfg(test)]
mod test_support;

fn fail<T>(message: String) -> T {
    eprintln!("error: {message}");
    process::exit(1)
}

/// Run the command-line driver with the distribution's static registrations.
pub fn run(
    providers: &'static [Provider],
    bundled: Option<fn() -> ModuleCatalog>,
    native: NativeHost,
) {
    let host = Host::new(providers, bundled, native).unwrap_or_else(fail);
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        eprintln!("Usage: hiko <command> [args]");
        eprintln!("Commands:");
        eprintln!("  {}  List extension modules and providers", modules::USAGE);
        eprintln!(
            "  run [--config <hiko.toml>] [--policy <name>] [--strict] [file.hml]  Compile and execute a program"
        );
        eprintln!(
            "  check [--config <hiko.toml>] [--policy <name>] [--strict] <file.hml>  Type-check without executing"
        );
        eprintln!("  fmt [--check] [--recurse] <file.hml|dir>...  Format Hiko source files");
        #[cfg(feature = "cli-lock")]
        eprintln!(
            "  install [--config <hiko.toml>] [--check]  Lock and download the dependencies in hiko.toml"
        );
        #[cfg(feature = "cli-lock")]
        eprintln!("  lock verify [--config <hiko.toml>]  Verify locked remote modules");
        eprintln!("  inspect-work <file.hml>  Print static bytecode opcode counts");
        eprintln!(
            "  disasm [--config <hiko.toml>] [--policy <name>] [--calls] [--function <name>] <file.hml>  Print bytecode, or one line per call site"
        );
        eprintln!(
            "  probe [--config <hiko.toml>] [--policy <name>] [--sizes <n,...>] <file.hml>  Measure one call per input size"
        );
        #[cfg(feature = "cli-hash")]
        eprintln!("  hash <file>...  Print BLAKE3 hashes for files");
        #[cfg(feature = "cli-hash")]
        eprintln!(
            "  bench <plan.json> <slot.json> <local_tuple.hml>  Measure one prepared call (S1)"
        );
        eprintln!(
            "  build-vm <config.toml> [--lock <hiko.lock.toml>] [--script <entry.hml>]  Generate a custom VM from a run config"
        );
        process::exit(1);
    }

    match args[1].as_str() {
        "modules" => modules::list(&host, &args[2..]).unwrap_or_else(fail),
        "run" => run::command(&host, &args[2..]),
        "check" => {
            let options = args::parse_check_args(&args[2..]);
            check::check_file(&host, &options);
        }
        "fmt" => {
            let options = args::parse_fmt_args(&args[2..]);
            fmt::fmt_files(&options);
        }
        "inspect-work" => {
            let path = args::parse_inspect_work_args(&args[2..]);
            inspect::inspect_work_file(&host, &path);
        }
        "disasm" => inspect::disasm_command(&host, &args[2..]),
        "probe" => inspect::probe_command(&host, &args[2..]),
        "bench" => {
            #[cfg(feature = "cli-hash")]
            bench::command(&args[2..]);
            #[cfg(not(feature = "cli-hash"))]
            {
                eprintln!("FEATURE_MISMATCH: bench requires cli-hash");
                process::exit(2);
            }
        }
        "install" => {
            #[cfg(feature = "cli-lock")]
            install::install_command(&args[2..]);
            #[cfg(not(feature = "cli-lock"))]
            {
                eprintln!("This build of hiko was compiled without the 'install' command");
                process::exit(1);
            }
        }
        "lock" => {
            #[cfg(feature = "cli-lock")]
            lock_verify::lock_command(&args[2..]);
            #[cfg(not(feature = "cli-lock"))]
            {
                eprintln!("This build of hiko was compiled without the 'lock' command");
                process::exit(1);
            }
        }
        "hash" => {
            #[cfg(feature = "cli-hash")]
            {
                if args.len() < 3 {
                    eprintln!("Usage: hiko hash <file>...");
                    process::exit(1);
                }
                hash_files(&args[2..]);
            }
            #[cfg(not(feature = "cli-hash"))]
            {
                eprintln!("This build of hiko was compiled without the 'hash' command");
                process::exit(1);
            }
        }
        "build-vm" => {
            let options = build_vm::parse_args(&args[2..]).unwrap_or_else(|e| {
                eprintln!("{e}");
                process::exit(1);
            });
            build_vm::command(&host, &options);
        }
        other => {
            eprintln!("Unknown command: {other}");
            eprintln!(
                "Try: hiko run [--config <hiko.toml>] [--policy <name>] [--strict] [file.hml]"
            );
            process::exit(1);
        }
    }
}

#[cfg(feature = "cli-hash")]
fn hash_files(paths: &[String]) {
    for path in paths {
        let bytes = fs::read(path).unwrap_or_else(|e| {
            eprintln!("Cannot read file '{path}': {e}");
            process::exit(1);
        });
        println!("blake3:{}  {}", blake3_hex(&bytes), path);
    }
}
