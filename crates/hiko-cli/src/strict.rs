use std::{
    collections::{BTreeSet, HashSet},
    process,
    sync::Arc,
};

use hiko_builtin_meta::{BuiltinSurface, builtin_meta, core_builtin_names};
use hiko_compile::chunk::{Chunk, CompiledProgram};
use hiko_compile::compiler::ImportSite;
use hiko_compile::decode::{Operands, decode_chunk};
use hiko_compile::op::Op;
use hiko_syntax::span::Span;
use hiko_vm::config::RunConfig;

use crate::{
    compile::Compiled,
    policy::{ResolvedPolicy, RuntimeSurface},
};

#[derive(Debug, Clone, PartialEq, Eq)]
struct StrictViolation {
    builtin: String,
    capability_path: Option<&'static str>,
    span: Option<Span>,
}

fn global_name(globals: &[Arc<str>], slot: usize) -> Result<String, String> {
    globals
        .get(slot)
        .map(|name| name.to_string())
        .ok_or_else(|| format!("global slot out of bounds: {slot}"))
}

fn scan_chunk_globals(
    chunk: &Chunk,
    import_span: impl Fn(usize) -> Option<Span>,
    globals: &[Arc<str>],
    defs: &mut HashSet<String>,
    reads: &mut Vec<(String, Option<Span>)>,
) -> Result<(), String> {
    for instr in decode_chunk(chunk).map_err(|e| e.to_string())? {
        match (instr.op, instr.operands) {
            (Op::GetGlobal, Operands::Index(slot)) => {
                reads.push((
                    global_name(globals, slot as usize)?,
                    import_span(instr.offset).or_else(|| chunk.span_at(instr.offset)),
                ));
            }
            (Op::SetGlobal, Operands::Index(slot)) => {
                defs.insert(global_name(globals, slot as usize)?);
            }
            _ => {}
        }
    }

    Ok(())
}

fn import_span(
    imports: &[ImportSite],
    index: usize,
    range: impl Fn(&ImportSite) -> &std::ops::Range<usize>,
) -> Option<Span> {
    // Both arenas grow in emission order, including empty ranges on cache hits.
    let i = imports.partition_point(|site| range(site).end <= index);
    let site = imports.get(i)?;
    range(site).contains(&index).then_some(site.span)
}

fn strict_violations(
    program: &CompiledProgram,
    imports: &[ImportSite],
    allowed_builtins: &BTreeSet<&'static str>,
) -> Result<Vec<StrictViolation>, String> {
    let mut defs = HashSet::new();
    let mut reads = Vec::new();

    let main_import = |offset| import_span(imports, offset, |site| &site.main);
    scan_chunk_globals(
        &program.main,
        main_import,
        &program.globals,
        &mut defs,
        &mut reads,
    )?;
    for (index, proto) in program.functions.iter().enumerate() {
        let import = import_span(imports, index, |site| &site.functions);
        scan_chunk_globals(
            &proto.chunk,
            |_| import,
            &program.globals,
            &mut defs,
            &mut reads,
        )?;
    }

    let mut violations = Vec::new();
    let mut seen = BTreeSet::new();

    for (name, span) in reads {
        if defs.contains(&name) {
            continue;
        }
        let Some(meta) = builtin_meta(&name) else {
            continue;
        };
        if allowed_builtins.contains(name.as_str()) {
            continue;
        }
        if seen.insert(name.clone()) {
            violations.push(StrictViolation {
                builtin: name.clone(),
                capability_path: meta.capability_path,
                span,
            });
        }
    }

    Ok(violations)
}

fn validate_strict_surface(
    program: &CompiledProgram,
    imports: &[ImportSite],
    config: Option<&RunConfig>,
) -> Result<(), Vec<StrictViolation>> {
    let allowed: BTreeSet<&'static str> = if let Some(config) = config {
        config.enabled_builtin_names()
    } else {
        core_builtin_names().collect()
    };

    match strict_violations(program, imports, &allowed) {
        Ok(violations) if violations.is_empty() => Ok(()),
        Ok(violations) => Err(violations),
        Err(message) => Err(vec![StrictViolation {
            builtin: message,
            capability_path: None,
            span: None,
        }]),
    }
}

/// Under `--strict`, reports builtins the active surface does not enable and
/// exits with 1 if there are any.
pub(super) fn enforce_strict_or_exit(
    compiled: &Compiled,
    config: Option<&RunConfig>,
    surface: &RuntimeSurface,
) {
    if let Err(violations) =
        validate_strict_surface(&compiled.program, &compiled.import_sites, config)
    {
        for violation in &violations {
            compiled.ctx.error(
                &strict_message(violation, surface),
                violation
                    .span
                    .and_then(|span| compiled.ctx.entry_span(span)),
            );
        }
        process::exit(1);
    }
}

fn strict_message(violation: &StrictViolation, surface: &RuntimeSurface) -> String {
    if let Some(path) = violation.capability_path {
        let hint = hiko_builtin_meta::capability_enable_hint(path);
        match surface {
            RuntimeSurface::CheckOnly => format!(
                "builtin '{}' is not enabled for checking without a policy (pass --config and {})",
                violation.builtin, hint
            ),
            RuntimeSurface::Policy(policy) => format!(
                "builtin '{}' is not enabled by the active policy (layer: RunConfig::build_vm; {}; {})",
                violation.builtin,
                policy.error_context(),
                hint
            ),
        }
    } else if builtin_meta(&violation.builtin)
        .is_some_and(|meta| matches!(meta.surface, BuiltinSurface::RuntimeOnly { .. }))
    {
        match surface {
            RuntimeSurface::CheckOnly => format!(
                "builtin '{}' is runtime-only and not part of the public checking surface (layer: internal builtin alias)",
                violation.builtin
            ),
            RuntimeSurface::Policy(policy) => format!(
                "builtin '{}' is runtime-only and not part of the public run-config surface (layer: internal builtin alias; {})",
                violation.builtin,
                policy.error_context()
            ),
        }
    } else {
        violation.builtin.clone()
    }
}

pub(super) fn runtime_error_message(message: &str, policy: &ResolvedPolicy) -> String {
    let Some(name) = message.strip_prefix("undefined global: ") else {
        return message.to_string();
    };
    let Some(meta) = builtin_meta(name) else {
        return message.to_string();
    };
    if let Some(path) = meta.capability_path {
        return format!(
            "builtin '{}' was not registered by the active policy-filtered VM (layer: RunConfig::build_vm; {}; {})",
            name,
            policy.error_context(),
            hiko_builtin_meta::capability_enable_hint(path)
        );
    }
    if matches!(meta.surface, BuiltinSurface::RuntimeOnly { .. }) {
        return format!(
            "runtime builtin '{}' was not registered by the active policy-filtered VM (layer: internal builtin alias / RunConfig::build_vm; {}). This usually means the supporting public capability family is missing from the active policy.",
            name,
            policy.error_context()
        );
    }
    message.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{policy::ManifestSource, test_support::compile_program};
    use std::path::PathBuf;

    #[test]
    fn strict_entry_labels_require_a_valid_range_even_with_imports() {
        use crate::diagnostics::DiagCtx;
        let ctx = DiagCtx::new("main.hml", "import Std.Option\nval café = exec".into());
        let entry = Span::new(0, 30, 34);
        let imports = [ImportSite {
            span: Span::new(0, 0, 17),
            main: 0..3,
            functions: 0..1,
        }];
        // Model entry bytecode directly: surface modules normally hide raw builtins.
        for (span, expected) in [
            (Some(entry), Some(entry)),
            (None, None),
            (Some(Span::dummy()), None),
            (Some(Span::new(0, 34, 30)), None),
            (Some(Span::new(0, 30, 35)), None),
            (Some(Span::new(0, 26, 34)), None),
            (Some(Span::new(0, 18, 26)), None),
            (Some(Span::new(1, 30, 34)), None),
        ] {
            let mut chunk = Chunk::default();
            chunk.emit_op(Op::GetGlobal);
            chunk.emit_u16(0);
            if let Some(span) = span {
                chunk.record_span(span);
            }
            chunk.emit_op(Op::GetGlobal);
            chunk.emit_u16(1);
            let mut reads = Vec::new();
            scan_chunk_globals(
                &chunk,
                |offset| import_span(&imports, offset, |site| &site.main),
                &["other".into(), "exec".into()],
                &mut HashSet::new(),
                &mut reads,
            )
            .unwrap();
            assert_eq!(reads[0].1, Some(imports[0].span));
            assert_eq!(
                reads[1].1.and_then(|s| ctx.entry_span(s)),
                expected,
                "{span:?}"
            );
        }
    }

    #[test]
    fn strict_violations_reports_disabled_builtin() {
        let program = compile_program("import Std.Exec\nval _ = Exec.run \"echo\" []");
        let allowed: BTreeSet<&'static str> = core_builtin_names().collect();
        let violations = strict_violations(&program, &[], &allowed).expect("scan should succeed");
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].builtin, "exec");
        assert_eq!(violations[0].capability_path, Some("capabilities.exec.run"));
    }

    #[test]
    fn strict_violations_ignores_shadowed_builtin_name() {
        let program = compile_program(
            r#"
val exec = fn x => x
val _ = exec ("echo", [])
"#,
        );
        let allowed: BTreeSet<&'static str> = core_builtin_names().collect();
        let violations = strict_violations(&program, &[], &allowed).expect("scan should succeed");
        assert!(violations.is_empty());
    }

    #[test]
    fn strict_validation_uses_run_config_surface() {
        let program = compile_program("import Std.Stdio\nval _ = Stdio.println \"ok\"");
        // The imported __Builtin.Stdio module body names every stdio
        // builtin, so the strict surface needs each leaf.
        let config = RunConfig::from_toml(
            r#"
[capabilities.stdio.print]
enabled = true
[capabilities.stdio.println]
enabled = true
[capabilities.stdio.eprint]
enabled = true
[capabilities.stdio.eprintln]
enabled = true
[capabilities.stdio.read_line]
enabled = true
[capabilities.stdio.read_stdin]
enabled = true
"#,
        )
        .expect("config should parse");
        assert!(validate_strict_surface(&program, &[], Some(&config)).is_ok());
    }

    #[test]
    fn strict_message_includes_layer_and_policy_context() {
        let violation = super::StrictViolation {
            builtin: "exec".to_string(),
            capability_path: Some("capabilities.exec.run"),
            span: None,
        };
        let surface = RuntimeSurface::Policy(ResolvedPolicy {
            manifest_path: PathBuf::from("/tmp/hiko.toml"),
            manifest_source: ManifestSource::ExplicitConfig,
            policy_name: "dev".to_string(),
            policy_path: PathBuf::from("/tmp/policies/dev.toml"),
        });
        let message = strict_message(&violation, &surface);
        assert!(message.contains("RunConfig::build_vm"), "got: {message}");
        assert!(message.contains("policy 'dev'"), "got: {message}");
        assert!(message.contains("capabilities.exec.run"), "got: {message}");
    }

    #[test]
    fn runtime_error_message_names_the_policy() {
        let policy = ResolvedPolicy {
            manifest_path: PathBuf::from("/tmp/hiko.toml"),
            manifest_source: ManifestSource::ExplicitConfig,
            policy_name: "core".to_string(),
            policy_path: PathBuf::from("/tmp/policies/core.policy.toml"),
        };
        let message = runtime_error_message("undefined global: exec", &policy);
        assert!(message.contains("policy 'core'"), "got: {message}");
        assert!(message.contains("capabilities.exec.run"), "got: {message}");
    }
}
