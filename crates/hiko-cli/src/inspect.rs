//! Static opcode counts (`inspect-work`), disassembly and call probes.

use std::fmt::Write;
use std::process;

use codespan_reporting::files::Files;
use hiko_compile::disasm::{
    call_sites, chunks, construct_counts, function_names, listing, selects,
};
use hiko_compile::{
    chunk::{Chunk, CompiledProgram},
    decode::decode_chunk,
};
use hiko_vm::config::RunConfig;

use crate::{
    Host,
    args::{ScriptOptions, parse_flag_value, parse_script_args},
    compile::{Compiled, compile_or_exit, compile_source_or_exit, read_source_or_exit},
    fail,
    policy::{
        ResolvedPolicy, RuntimeSurface, load_policy_config, load_surface_config,
        resolve_runtime_surface,
    },
    strict::runtime_error_message,
};

const DISASM_USAGE: &str = "Usage: hiko disasm [--config <hiko.toml>] [--policy <name>] [--calls] [--function <name>] <file.hml>";
const PROBE_USAGE: &str =
    "Usage: hiko probe [--config <hiko.toml>] [--policy <name>] [--sizes <n,n,...>] <file.hml>";

fn usage_error(message: &str, usage: &str) -> ! {
    eprintln!("{message}");
    eprintln!("{usage}");
    process::exit(1);
}

/// Parse `--config`, `--policy` and the script path; `own(args, i)` takes the
/// command's own flags and returns how many arguments it consumed at `i`.
fn script_options(
    args: &[String],
    usage: &str,
    mut own: impl FnMut(&[String], usize) -> usize,
) -> ScriptOptions {
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let consumed = own(args, i);
        if consumed > 0 {
            i += consumed;
            continue;
        }
        let arg = args[i].as_str();
        if arg == "--strict" || arg == "--workers" || arg.starts_with("--workers=") {
            usage_error(&format!("Unknown option: {arg}"), usage);
        }
        rest.push(args[i].clone());
        i += 1;
    }
    parse_script_args(&rest, usage, true)
}

pub(crate) fn disasm_command(host: &Host, args: &[String]) {
    let (mut calls, mut only) = (false, None);
    let options = script_options(args, DISASM_USAGE, |args, i| {
        if args[i] == "--calls" {
            calls = true;
            return 1;
        }
        parse_flag_value(args, "--function", i, DISASM_USAGE).map_or(0, |(value, consumed)| {
            only = Some(value.to_string());
            consumed
        })
    });
    let config = load_surface_config(&resolve_runtime_surface(&options));
    let path = options.script_path.expect("disasm requires a script");
    let compiled = compile_or_exit(&path, host.inspect(config.as_ref()));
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
/// builds heap values, for the functions `only` selects.
fn calls_report(compiled: &Compiled, only: Option<&str>) -> Result<String, String> {
    let program = &compiled.program;
    let (files, file) = (&compiled.ctx.files, compiled.ctx.file_id);
    let names = function_names(program)?;
    let name_of = |function: Option<usize>| function.map_or("<main>", |f| names[f].as_str());
    let selected = |name: &str| only.is_none_or(|selector| selects(selector, name));
    let mut out = String::new();
    for site in call_sites(program)? {
        let caller = name_of(site.function);
        if !selected(caller) {
            continue;
        }
        let at = match site.span {
            None => "-".to_string(),
            Some(_) if compiled.imports => "unmapped".to_string(),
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
        writeln!(
            out,
            "call fn={caller} fn_arity={arity} at={at} op={:?} path={} argc={} target={target} tuple_arg={}",
            site.op,
            site.path.as_str(),
            site.argc,
            if site.tuple_arg { "yes" } else { "no" },
        )
        .unwrap();
    }
    for (function, chunk) in chunks(program) {
        let counts = construct_counts(chunk)?;
        if counts.is_empty() || !selected(name_of(function)) {
            continue;
        }
        let counts: Vec<String> = counts.iter().map(|(op, n)| format!("{op:?}={n}")).collect();
        writeln!(out, "build fn={} {}", name_of(function), counts.join(" ")).unwrap();
    }
    Ok(out)
}

pub(crate) fn probe_command(host: &Host, args: &[String]) {
    let mut sizes = vec![0, 10, 100, 1000];
    let options = script_options(args, PROBE_USAGE, |args, i| {
        parse_flag_value(args, "--sizes", i, PROBE_USAGE).map_or(0, |(value, consumed)| {
            sizes = parse_sizes(value);
            consumed
        })
    });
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

    let list: Vec<String> = sizes.iter().map(u64::to_string).collect();
    println!("probe file={path} sizes={}", list.join(","));
    let run = |entry: String| {
        measure(
            host,
            &path,
            format!("{source}\n{entry}\n"),
            &config,
            &policy,
        )
    };
    let mut rows = Vec::with_capacity(sizes.len());
    for &n in &sizes {
        let base = run(format!("val _ = setup {n}"));
        let full = run(format!("val _ = probe (setup {n})"));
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

fn measure(
    host: &Host,
    path: &str,
    source: String,
    config: &RunConfig,
    policy: &ResolvedPolicy,
) -> Cost {
    let (loader, selected) = host.select(config);
    let compiled = compile_source_or_exit(path, source, loader);
    let mut vm = selected
        .prepare()
        .unwrap_or_else(fail)
        .into_builder(compiled.program)
        .build();
    if vm.fuel_budget().is_none() {
        vm.set_max_work(u64::MAX);
    }
    vm.enable_output_capture();
    if let Err(error) = vm.run() {
        let message = runtime_error_message(&error.message, policy);
        compiled.ctx.error(&message, vm.error_span());
        process::exit(1);
    }
    let work = vm.fuel_budget().expect("work budget set above").used();
    #[cfg(feature = "heap-metrics")]
    let allocs = Some(vm.heap().successful_allocations());
    #[cfg(not(feature = "heap-metrics"))]
    let allocs = None;
    Cost { work, allocs }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FunctionWorkStat {
    name: Option<String>,
    arity: u8,
    static_opcodes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WorkInspection {
    main_static_opcodes: usize,
    functions: Vec<FunctionWorkStat>,
}

impl WorkInspection {
    fn total_static_opcodes(&self) -> usize {
        self.main_static_opcodes
            + self
                .functions
                .iter()
                .map(|function| function.static_opcodes)
                .sum::<usize>()
    }
}

fn count_chunk_opcodes(chunk: &Chunk) -> Result<usize, String> {
    Ok(decode_chunk(chunk).map_err(|e| e.to_string())?.len())
}

fn inspect_program_work(program: &CompiledProgram) -> Result<WorkInspection, String> {
    let main_static_opcodes = count_chunk_opcodes(&program.main)?;
    let mut functions = Vec::with_capacity(program.functions.len());

    for proto in &*program.functions {
        functions.push(FunctionWorkStat {
            name: proto.name.clone(),
            arity: proto.arity,
            static_opcodes: count_chunk_opcodes(&proto.chunk)?,
        });
    }

    Ok(WorkInspection {
        main_static_opcodes,
        functions,
    })
}

pub(super) fn inspect_work_file(host: &Host, path: &str) {
    let compiled = compile_or_exit(path, host.inspect(None));
    let inspection = inspect_program_work(&compiled.program).unwrap_or_else(fail);

    println!("file: {path}");
    println!("main_static_opcodes: {}", inspection.main_static_opcodes);
    println!("function_count: {}", inspection.functions.len());
    for (idx, function) in inspection.functions.iter().enumerate() {
        let name = function.name.as_deref().unwrap_or("<lambda>");
        println!(
            "function[{idx}]: name={name} arity={} static_opcodes={}",
            function.arity, function.static_opcodes
        );
    }
    println!(
        "total_static_opcodes: {}",
        inspection.total_static_opcodes()
    );
    println!(
        "note: max_work currently counts executed opcodes, so loops, recursion, and repeated calls can consume more work than these static totals."
    );
}

#[cfg(test)]
mod tests {
    use super::inspect_program_work;
    use crate::test_support::compile_program;

    #[test]
    fn inspect_program_work_reports_named_function_counts() {
        let program = compile_program(
            r#"
fun inc x = x + 1
val answer = inc 41
"#,
        );
        let inspection = inspect_program_work(&program).expect("inspect should succeed");
        assert!(inspection.main_static_opcodes > 0);
        assert_eq!(inspection.functions.len(), 1);
        assert_eq!(inspection.functions[0].name.as_deref(), Some("inc"));
        assert_eq!(
            inspection.total_static_opcodes(),
            inspection.main_static_opcodes + inspection.functions[0].static_opcodes
        );
    }
}
