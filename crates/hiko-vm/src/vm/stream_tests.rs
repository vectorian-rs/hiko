//! Exercise actual VM dispatch (including worker roots), not the raw output stubs.
use super::{OutputSink, report_order_tests::vms};
use crate::test_support::compile_source_hermetic;
use crate::threaded::ThreadedRuntime;
use std::io::{self, ErrorKind};
use std::sync::{Arc, Mutex};

struct Sink {
    writes: Mutex<Vec<String>>,
    fail_at: usize,
    prefix: usize,
}

impl Sink {
    fn new(fail_at: usize, prefix: usize) -> Arc<Self> {
        Arc::new(Self {
            writes: Mutex::default(),
            fail_at,
            prefix,
        })
    }
}

impl OutputSink for Sink {
    fn is_operational_error(&self, error: &io::Error) -> bool {
        error.kind() == ErrorKind::BrokenPipe
    }

    fn write(&self, _: &str) -> io::Result<()> {
        panic!("expected counted write")
    }
    fn write_counted(&self, text: &str) -> Result<(), (usize, io::Error)> {
        let mut writes = self.writes.lock().unwrap();
        if writes.len() == self.fail_at {
            let n = text.len().min(self.prefix);
            writes.push(text[..n].to_string());
            Err((n, ErrorKind::BrokenPipe.into()))
        } else {
            writes.push(text.to_string());
            Ok(())
        }
    }
}

fn run(source: &str, fail_at: usize, prefix: usize, verify: impl Fn(&[String])) {
    let program = compile_source_hermetic(source);
    for threaded in [false, true] {
        for (_, mut vm) in vms(&program) {
            let sink = Sink::new(fail_at, prefix);
            vm.set_output_sink(sink.clone());
            vm.set_error_sink(sink.clone());
            vm.set_max_io_bytes(4096);
            if threaded {
                let runtime = ThreadedRuntime::new(1);
                let pid = runtime.spawn_root_vm(vm);
                runtime.run_to_completion().unwrap();
                assert_eq!(runtime.failure(pid), None);
            } else {
                vm.run().unwrap();
                let used: usize = sink.writes.lock().unwrap().iter().map(String::len).sum();
                assert_eq!(vm.io_bytes_used(), used as u64);
                assert_eq!(vm.heap.remaining_io_bytes(), Some(4096 - used as u64));
            }
            verify(&sink.writes.lock().unwrap());
        }
    }
}

/// Effects declared inside a structure are private. Compile the real facade
/// with a test provider in the same scope, not a second set of effect tags.
#[test]
fn filesystem_provider_resumes_public_operations_without_io() {
    use hiko_compile::compiler::{Compiler, EmbeddedModule, EmbeddedSources, ModuleLoaderOptions};
    use hiko_syntax::{lexer::Lexer, parser::Parser};
    const FS: &str = include_str!("../../../../libraries/Std-v0.1.0/modules/Filesystem.hml");
    const RESULT: &str = include_str!("../../../../libraries/Std-v0.1.0/modules/Result.hml");
    let facade = format!(
        r#"import Std.Result
{}
    fun fake f = handle f () with
        return x => x
      | ReadText path k => resume k (Result.Ok ("read:" ^ path))
      | WriteText _ k => resume k (Result.Err (Io Interrupted))
end"#,
        FS.trim_end().strip_suffix("end").unwrap()
    );
    let modules =
        [("Std.Result", RESULT), ("Std.Filesystem", facade.leak())].map(|(import_name, source)| {
            EmbeddedModule {
                import_name,
                source,
                version: "0.1.0",
                dependencies: &[],
                base_url: "https://example.invalid/Std-v0.1.0",
                blake3: hiko_common::blake3_hex(source.as_bytes()).leak(),
            }
        });
    let source = r#"import Std.Filesystem
import Std.Result
val result = Filesystem.fake (fn () =>
  case Filesystem.read_text "virtual" of
      Result.Ok "read:virtual" =>
        (case Filesystem.write_text "virtual" "data" of
            Result.Err (Filesystem.Io Filesystem.Interrupted) => true
          | _ => false)
    | _ => false)"#;
    let program = Parser::new(Lexer::new(source, 0).tokenize().unwrap())
        .parse_program()
        .unwrap();
    let (program, _) = Compiler::compile_embedded(
        program,
        ModuleLoaderOptions {
            embedded: Some(Box::leak(Box::new(EmbeddedSources {
                modules: Box::leak(Box::new(modules)),
            }))),
            ..Default::default()
        },
    )
    .unwrap();
    for (engine, mut vm) in vms(&program) {
        vm.set_max_io_bytes(0);
        vm.run().unwrap();
        assert!(
            matches!(vm.get_global("result"), Some(super::Value::Bool(true))),
            "{engine}"
        );
    }
}

#[test]
fn stream_partial_write_flush_and_success() {
    for name in ["print", "println", "eprint", "eprintln"] {
        let expected = if name.ends_with("ln") { "abc\n" } else { "abc" };
        for (fail_at, prefix) in [(0, 0), (0, 1), (0, expected.len()), (1, expected.len())] {
            let pattern = if fail_at == 0 {
                "Result.Err (Stdio.Io Stdio.Other)"
            } else {
                "Result.Ok ()"
            };
            run(
                &format!(
                    r#"import Std.Result
                import Std.Stdio
                import Std.Testing
                val _ = case Stdio.{name} "abc" of
                    {pattern} => () | _ => Testing.fail "wrong write outcome""#
                ),
                fail_at,
                prefix,
                |writes| assert_eq!(writes, [&expected[..prefix]]),
            );
        }
    }
}

#[test]
fn host_refusal_is_terminal_even_when_the_result_is_ignored() {
    struct Denied;
    impl OutputSink for Denied {
        fn write(&self, _: &str) -> io::Result<()> {
            Err(ErrorKind::PermissionDenied.into())
        }
    }
    let program = compile_source_hermetic(
        r#"import Std.Stdio
        val _ = Stdio.print "denied""#,
    );
    for (_, mut vm) in vms(&program) {
        vm.set_output_sink(Arc::new(Denied));
        assert!(vm.run().unwrap_err().message.contains("stdout"));
        assert_eq!(vm.io_bytes_used(), 0);
    }
}

#[test]
fn stream_capture_retains_only_complete_scalars_even_on_terminal_failure() {
    struct Partial(ErrorKind);
    impl OutputSink for Partial {
        fn is_operational_error(&self, error: &io::Error) -> bool {
            error.kind() == ErrorKind::Interrupted
        }

        fn write(&self, _: &str) -> io::Result<()> {
            panic!("expected counted write")
        }
        fn write_counted(&self, text: &str) -> Result<(), (usize, io::Error)> {
            assert_eq!(text, "aé");
            Err((2, self.0.into()))
        }
    }
    let program = compile_source_hermetic(
        r#"import Std.Stdio
        import Std.Result
        val result = case Stdio.print "aé" of
            Result.Err (Stdio.Io Stdio.Interrupted) => true | _ => false"#,
    );
    for kind in [ErrorKind::Interrupted, ErrorKind::Other] {
        for (_, mut vm) in vms(&program) {
            vm.enable_output_capture();
            vm.set_output_sink(Arc::new(Partial(kind)));
            vm.set_max_io_bytes(3);
            let run = vm.run();
            if kind == ErrorKind::Other {
                assert!(run.unwrap_err().message.contains("stdout"));
            } else {
                run.unwrap();
                assert!(matches!(
                    vm.get_global("result"),
                    Some(super::Value::Bool(true))
                ));
            }
            assert_eq!(vm.get_output(), ["a"]);
            assert_eq!(vm.io_bytes_used(), 2);
            assert_eq!(vm.heap.remaining_io_bytes(), Some(1));
        }
    }
}

#[test]
fn stream_report_preserves_prefix_and_stops() {
    for call in [
        "Report.print",
        "Report.print_all",
        "Report.report (fn _ => true)",
    ] {
        // Summary, header, separator and first data row.
        for fail_at in 0..=3 {
            run(
                &format!(
                    r#"import Std.Option
                import Sre.Health
                import Sre.Report
                import Std.Stdio
                import Std.Result
                import Std.Testing
                val _ = case {call} ("source", [("alarm",Health.Critical,Option.None,"details")]) of
                    Result.Err (Report.Output (Stdio.Io Stdio.Other)) => ()
                  | _ => Testing.fail "missing output cause""#
                ),
                fail_at,
                2,
                |writes| {
                    assert_eq!(writes.len(), fail_at + 1);
                    assert_eq!(writes[fail_at].len(), 2);
                    if fail_at > 0 {
                        assert!(writes[0].starts_with("status=CRIT source=source"));
                    }
                    if fail_at > 1 {
                        assert!(writes[1].starts_with("| STATUS"));
                    }
                },
            );
        }
    }
}

#[test]
fn stream_log_preserves_sink_error_at_emit() {
    run(
        r#"import Std.Log
        import Std.Result
        import Std.Testing
        import Std.Stdio
        val result = Log.to_stderr Log.Info (fn () => let
          val _ = Testing.check (Result.is_ok (Log.emit_debug "app" "hidden")) "filtered"
        in Log.emit_info "app" "shown" end)
        val _ = case result of Result.Err (Log.Output (Stdio.Io Stdio.Other)) => ()
          | _ => Testing.fail "wrong log error""#,
        0,
        2,
        |writes| assert_eq!(writes.len(), 1),
    );
}

#[test]
fn stream_lines_preserve_cr_and_share_input_with_read_stdin() {
    let program = compile_source_hermetic(
        r#"import Std.Stdio
        import Std.Result
        import Std.Option
        import Std.Testing
        val _ = Testing.equal (Stdio.read_line ()) (Result.Ok (Option.Some "")) "blank"
        val _ = Testing.equal (Stdio.read_line ()) (Result.Ok (Option.Some "x\r")) "CR"
        val _ = Testing.equal (Stdio.read_stdin ()) (Result.Ok " y\n") "remaining"
        val _ = Testing.equal (Stdio.read_line ()) (Result.Ok Option.None) "eof"
        val _ = Testing.equal (Stdio.read_stdin ()) (Result.Ok "") "empty""#,
    );
    for (_, mut vm) in vms(&program) {
        vm.set_stdin_override("\nx\r\n y\n".to_string());
        vm.run().unwrap();
        assert_eq!(vm.io_bytes_used(), 7);
    }
}
