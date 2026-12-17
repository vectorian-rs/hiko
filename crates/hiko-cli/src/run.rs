use std::{env, process, sync::Arc};

use hiko_vm::config::RunConfig;
use hiko_vm::threaded::ThreadedRuntime;
use hiko_vm::vm::{StderrOutputSink, StdoutOutputSink, VM};

use crate::{
    Host,
    args::{ScriptOptions, parse_run_args},
    compile::compile_or_exit,
    fail,
    policy::{RuntimeSurface, auto_project_manifest, load_policy_config, resolve_runtime_surface},
    strict::{enforce_strict_or_exit, runtime_error_message},
};

pub(super) fn command(host: &Host, args: &[String]) {
    let options = parse_run_args(args);
    #[cfg(feature = "heap-metrics")]
    let metrics = hiko_vm::heap_metrics::Collection::from_env().unwrap_or_else(|error| {
        eprintln!("{error}");
        process::exit(1);
    });
    run_file(host, &options);
    // run_file's VM/runtime (including retained threaded root and joined
    // workers) must be dropped before validating heap completeness.
    #[cfg(feature = "heap-metrics")]
    if let Some(metrics) = metrics {
        metrics.finish().unwrap_or_else(|error| {
            eprintln!("{error}");
            process::exit(1);
        });
    }
}

fn resolve_run_target(config: &RunConfig, script_path: Option<&str>) -> String {
    if let Some(path) = script_path {
        return path.to_string();
    }
    if let Some(entry) = &config.entry {
        return entry.clone();
    }
    eprintln!(
        "Usage: hiko run [--config <hiko.toml>] [--policy <name>] [--strict] [--workers <n>] [file.hml]"
    );
    process::exit(1);
}

fn run_file(host: &Host, options: &ScriptOptions) {
    let surface = resolve_runtime_surface(options);
    let RuntimeSurface::Policy(policy) = &surface else {
        eprintln!(
            "run requires a runtime policy; register a named policy in hiko.toml and use: hiko run --config /path/to/hiko.toml --policy core script.hml"
        );
        process::exit(1);
    };
    eprintln!("info: {}", surface.describe());
    let config = load_policy_config(policy);
    let path = resolve_run_target(&config, options.script_path.as_deref());
    if options.config_path.is_none() && options.script_path.is_none() {
        let cwd = env::current_dir().unwrap_or_else(|e| {
            eprintln!("Cannot determine current working directory: {e}");
            process::exit(1);
        });
        let target = auto_project_manifest(Some(&path), &cwd).unwrap_or_else(|message| {
            eprintln!("{message}");
            process::exit(1);
        });
        if target.as_ref() != Some(&policy.manifest_path) {
            eprintln!(
                "Configured entry belongs to a different project; select policy explicitly with --config '{}'",
                policy.manifest_path.display()
            );
            process::exit(1);
        }
    }
    let (loader, selected) = host.select(&config);
    let compiled = compile_or_exit(&path, loader);
    if options.strict {
        enforce_strict_or_exit(&compiled, Some(&config), &surface);
    }

    let mut vm = selected
        .prepare()
        .unwrap_or_else(fail)
        .into_builder(compiled.program)
        .build();
    report_exec_notes(&vm);
    vm.set_output_sink(Arc::new(StdoutOutputSink::default()));
    vm.set_error_sink(Arc::new(StderrOutputSink));
    if config.requires_runtime() {
        let runtime = ThreadedRuntime::new(options.workers);
        let pid = runtime.spawn_root_vm(vm);
        if let Err(message) = runtime.run_to_completion() {
            compiled.ctx.error(&message, None);
            process::exit(1);
        }

        if let Some(failure) = runtime.failure(pid) {
            let message = runtime_error_message(&failure.to_string(), policy);
            compiled.ctx.error(&message, None);
            process::exit(1);
        }
        return;
    }

    if let Err(e) = vm.run() {
        let message = runtime_error_message(&e.message, policy);
        compiled.ctx.error(&message, vm.error_span());
        process::exit(1);
    }
}

/// Allowed executables with weaker protection than this platform gives.
fn report_exec_notes(vm: &VM) {
    for note in vm.exec_policy_notes() {
        eprintln!("info: {note}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_run_target_prefers_cli_script() {
        let config = RunConfig {
            entry: Some("scripts/default.hml".to_string()),
            ..RunConfig::default()
        };
        assert_eq!(
            resolve_run_target(&config, Some("scripts/override.hml")),
            "scripts/override.hml"
        );
    }

    #[test]
    fn resolve_run_target_uses_config_entry() {
        let config = RunConfig {
            entry: Some("scripts/default.hml".to_string()),
            ..RunConfig::default()
        };
        assert_eq!(resolve_run_target(&config, None), "scripts/default.hml");
    }
}
