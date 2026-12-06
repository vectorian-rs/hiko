//! `hiko disasm` and `hiko probe`: what a program compiles to, and what one
//! call costs. Both print `key=value` lines so scripts and tests can read them.

use std::process;

use codespan_reporting::files::Files;
use hiko_compile::compiler::ExtensionSurface;
use hiko_compile::disasm::{call_sites, chunks, construct_counts, function_names, listing};
use hiko_syntax::ast::DeclKind;
use hiko_syntax::lexer::Lexer;
use hiko_syntax::parser::Parser;
use hiko_vm::config::RunConfig;

use super::{
    Compiled, RuntimeSurface, build_vm_or_exit, compile_or_exit, compile_source_or_exit,
    extension_surface_or_exit, load_policy_config, parse_flag_value, parse_script_args,
    read_source_or_exit, resolve_runtime_surface,
};

const DISASM_USAGE: &str = "Usage: hiko disasm [--calls] [--function <prefix>] <file.hml>";
const PROBE_USAGE: &str =
    "Usage: hiko probe [--config <hiko.toml>] [--policy <name>] [--sizes <n,n,...>] <file.hml>";

fn usage_error(message: &str, usage: &str) -> ! {
    eprintln!("{message}");
    eprintln!("{usage}");
    process::exit(1);
}

pub(crate) fn disasm_command(args: &[String]) {
    let (mut calls, mut only, mut path) = (false, None, None);
    let mut i = 0;
    while i < args.len() {
        if let Some((value, consumed)) = parse_flag_value(args, "--function", i, DISASM_USAGE) {
            only = Some(value.to_string());
            i += consumed;
            continue;
        }
        match args[i].as_str() {
            "--calls" => calls = true,
            arg if arg.starts_with('-') => {
                usage_error(&format!("Unknown option: {arg}"), DISASM_USAGE)
            }
            arg if path.is_none() => path = Some(arg.to_string()),
            arg => usage_error(&format!("Unexpected extra argument: {arg}"), DISASM_USAGE),
        }
        i += 1;
    }
    let Some(path) = path else {
        usage_error("missing <file.hml>", DISASM_USAGE)
    };
    let compiled = compile_or_exit(&path, ExtensionSurface::default());
    let result = if calls {
        calls_report(&compiled, only.as_deref())
    } else {
        listing(&compiled.program, only.as_deref())
    };
    match result {
        Ok(text) => print!("{text}"),
        Err(message) => {
            eprintln!("error: {message}");
            process::exit(1);
        }
    }
}

/// One `call` line per call site and one `build` line per function that
/// builds heap values, for the functions whose name starts with `only`.
fn calls_report(compiled: &Compiled, only: Option<&str>) -> Result<String, String> {
    let program = &compiled.program;
    let (files, file) = (&compiled.ctx.files, compiled.ctx.file_id);
    let source = files.source(file).map_err(|e| e.to_string())?;
    let names = function_names(program)?;
    let name_of = |function: Option<usize>| function.map_or("<main>", |f| names[f].as_str());
    let selected = |name: &str| only.is_none_or(|prefix| name.starts_with(prefix));
    // Imported modules share the entry file's span file id, so a span can be
    // mapped to a position only when the entry file imports nothing.
    let positions = !has_imports(source);
    let mut out = String::new();
    for site in call_sites(program)? {
        let caller = name_of(site.function);
        if !selected(caller) {
            continue;
        }
        let at = match site.span {
            None => "-".to_string(),
            Some(_) if !positions => "unmapped".to_string(),
            Some(span) => {
                let location = files
                    .location(file, span.start as usize)
                    .map_err(|e| e.to_string())?;
                format!("{}:{}", location.line_number, location.column_number)
            }
        };
        let target = site.target.map_or("-", |t| names[t].as_str());
        // A top-level function's wrapper and flat entry share a name.
        let arity = site.function.map_or(0, |f| program.functions[f].arity);
        out.push_str(&format!(
            "call fn={caller} fn_arity={arity} at={at} op={:?} path={} argc={} target={target} tuple_arg={}\n",
            site.op,
            site.path.as_str(),
            site.argc,
            if site.tuple_arg { "yes" } else { "no" },
        ));
    }
    for (function, chunk) in chunks(program) {
        let counts = construct_counts(chunk)?;
        if counts.is_empty() || !selected(name_of(function)) {
            continue;
        }
        let counts: Vec<String> = counts.iter().map(|(op, n)| format!("{op:?}={n}")).collect();
        out.push_str(&format!(
            "build fn={} {}\n",
            name_of(function),
            counts.join(" ")
        ));
    }
    Ok(out)
}

/// The source already compiled, so it lexes and parses.
fn has_imports(source: &str) -> bool {
    let tokens = Lexer::new(source, 0)
        .tokenize()
        .expect("compiled source lexes");
    let program = Parser::new(tokens)
        .parse_program()
        .expect("compiled source parses");
    program.decls.iter().any(|decl| {
        matches!(
            decl.kind,
            DeclKind::Import(_) | DeclKind::ImportWithNames(..)
        )
    })
}

pub(crate) fn probe_command(args: &[String]) {
    let mut sizes = vec![0, 10, 100, 1000];
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if let Some((value, consumed)) = parse_flag_value(args, "--sizes", i, PROBE_USAGE) {
            sizes = parse_sizes(value);
            i += consumed;
        } else if matches!(args[i].as_str(), "--strict" | "--workers")
            || args[i].starts_with("--workers=")
        {
            usage_error(&format!("Unknown option: {}", args[i]), PROBE_USAGE);
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    let options = parse_script_args(&rest, PROBE_USAGE, true);
    let RuntimeSurface::Policy(policy) = resolve_runtime_surface(&options) else {
        eprintln!(
            "probe requires a runtime policy; register a named policy in hiko.toml and use: hiko probe --config /path/to/hiko.toml --policy core probe.hml"
        );
        process::exit(1);
    };
    // One VM, without the process runtime: a probe that spawns fails.
    let config = load_policy_config(&policy);
    let path = options.script_path.expect("probe requires a script");
    let source = read_source_or_exit(&path);

    let vm = if cfg!(feature = "register-vm") {
        "register"
    } else {
        "stack"
    };
    let list: Vec<String> = sizes.iter().map(u64::to_string).collect();
    println!("probe file={path} vm={vm} sizes={}", list.join(","));
    let mut rows = Vec::with_capacity(sizes.len());
    for &n in &sizes {
        let base = measure(&path, &format!("{source}\nval _ = setup {n}\n"), &config);
        let full = measure(
            &path,
            &format!("{source}\nval _ = probe (setup {n})\n"),
            &config,
        );
        let row = Cost {
            work: full.work.saturating_sub(base.work),
            allocs: full
                .allocs
                .zip(base.allocs)
                .map(|(f, b)| f.saturating_sub(b)),
        };
        println!("size={n} work={} allocs={}", row.work, show(row.allocs));
        rows.push((n, row));
    }
    for pair in rows.windows(2) {
        let ((a, x), (b, y)) = (&pair[0], &pair[1]);
        let per = |from: u64, to: u64| format!("{:.2}", (to as f64 - from as f64) / (b - a) as f64);
        let allocs = x
            .allocs
            .zip(y.allocs)
            .map_or("n/a".into(), |(from, to)| per(from, to));
        println!(
            "growth {a}..{b} work/elem={} allocs/elem={allocs}",
            per(x.work, y.work)
        );
    }
}

fn parse_sizes(value: &str) -> Vec<u64> {
    let sizes: Option<Vec<u64>> = value.split(',').map(|s| s.trim().parse().ok()).collect();
    match sizes {
        Some(sizes) if !sizes.is_empty() && sizes.is_sorted_by(|a, b| a < b) => sizes,
        _ => usage_error(
            &format!("--sizes expects increasing non-negative integers, got '{value}'"),
            PROBE_USAGE,
        ),
    }
}

/// What one run cost: VM work (executed instructions plus GC charges) and, in
/// `heap-metrics` builds, GC object allocations.
struct Cost {
    work: u64,
    allocs: Option<u64>,
}

fn show(value: Option<u64>) -> String {
    value.map_or("n/a".into(), |v| v.to_string())
}

fn measure(path: &str, source: &str, config: &RunConfig) -> Cost {
    let compiled = compile_source_or_exit(
        path,
        source.to_string(),
        extension_surface_or_exit(Some(config)),
    );
    let mut vm = build_vm_or_exit(config, compiled.program);
    if vm.fuel_budget().is_none() {
        vm.set_max_work(u64::MAX);
    }
    vm.enable_output_capture();
    if let Err(error) = vm.run() {
        compiled.ctx.error(&error.message, vm.error_span());
        process::exit(1);
    }
    let work = vm.fuel_budget().map_or(0, |budget| budget.used());
    #[cfg(feature = "heap-metrics")]
    let allocs = Some(vm.heap().successful_allocations());
    #[cfg(not(feature = "heap-metrics"))]
    let allocs = None;
    Cost { work, allocs }
}
