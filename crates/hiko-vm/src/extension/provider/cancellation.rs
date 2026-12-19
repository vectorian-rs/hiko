//! Cooperative job checkpoints and real sibling races are different contracts.
use super::*;
use crate::builder::VMBuilder;
use crate::io_backend::{IoBackend, IoRequest, IoResult, IoToken};
use crate::process::{ProcessFailure, ProcessStatus};
use crate::runtime::Runtime;
use crate::threaded::ThreadedRuntime;
use hiko_compile::chunk::CompiledProgram;
use hiko_compile::compiler::{Compiler, ModuleLoaderOptions};
use hiko_syntax::{lexer::Lexer, parser::Parser};
use std::sync::mpsc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Queued,
    Working,
    Constructed,
    Completed,
}

fn success(payload: SendableValue) -> SendableValue {
    SendableValue::Data {
        tag: hiko_builtin_meta::RESULT_OK_TAG,
        fields: vec![payload],
    }
}

// The inline VM calls ExtensionJob::run directly. Inject cancellation at the
// boundary, not by pretending the blocked scheduler can run another fiber.
#[test]
fn cooperative_cancellation_retains_charges_and_slot_until_exit() {
    for name in ["github_issue_list", "aws_sqs_list_queues"] {
        for phase in [Phase::Queued, Phase::Working, Phase::Constructed] {
            let mut heap = Heap::new();
            heap.set_max_host_work(10);
            heap.set_max_io_bytes(10);
            let budgets = NativeHost::Trusted {
                max_live_calls: 1,
                max_calls: 1,
            }
            .budgets()
            .unwrap();
            let live = budgets.live.clone();
            let job = ExtensionJob::new(
                name.into(),
                Box::new(move |ctx| {
                    assert!(phase != Phase::Queued);
                    ctx.work(2)?;
                    ctx.transferred(3)?;
                    if phase == Phase::Working {
                        ctx.cancel();
                        assert_eq!(live.used(), 1);
                        ctx.work(1)?;
                        panic!("started another action or page");
                    }
                    let result = success(if name == "github_issue_list" {
                        SendableValue::String("[]".into())
                    } else {
                        SendableValue::List(vec![])
                    });
                    ctx.cancel();
                    assert_eq!(live.used(), 1);
                    Ok(result)
                }),
                budgets.admit(&mut heap).unwrap(),
                JobContext::new(&heap, None),
            );
            if phase == Phase::Queued {
                job.context.cancel();
            }
            assert_eq!(job.run().unwrap_err(), "provider cancelled");
            assert_eq!(budgets.live.used(), 0);
            assert_eq!(budgets.calls.used(), 1);
            let expected = if phase == Phase::Queued {
                (1, 0)
            } else {
                (3, 3)
            };
            assert_eq!((heap.host_work_used(), heap.io_bytes_used()), expected);
        }
    }
}

const WAIT: Duration = Duration::from_secs(5);

// Release the winning sibling only at the selected checkpoint. The parent
// must then cancel the provider through Fiber.first, not a test-side cancel.
struct Race {
    phase: Phase,
    ready: mpsc::Sender<()>,
    winner: Mutex<mpsc::Receiver<()>>,
    cancelled: mpsc::Sender<()>,
    resume: Mutex<mpsc::Receiver<()>>,
    request: mpsc::Sender<IoRequest>,
}

impl Race {
    fn checkpoint(&self, phase: Phase) {
        if self.phase == phase {
            self.ready.send(()).unwrap();
            self.resume.lock().unwrap().recv_timeout(WAIT).unwrap();
        }
    }
}

impl IoBackend for Race {
    fn register(&self, _: IoToken, request: IoRequest) -> Result<(), String> {
        self.request.send(request).unwrap();
        Ok(())
    }
    fn cancel(&self, _: IoToken) {
        self.cancelled.send(()).unwrap();
    }
    fn poll(&self) -> Vec<(IoToken, IoResult)> {
        vec![]
    }
}

static MOCK: Extension = Extension {
    name: "github",
    types: &[],
    modules: &[],
    requires: &[],
    configure: |_| Ok(Arc::new(())),
    builtins: &[
        ExtensionBuiltin {
            name: "github_issue_list",
            signature: BuiltinTypeSignature {
                vars: &[],
                ty: GITHUB_ISSUE_LIST,
            },
            func: ExtensionFn::Async(|_, heap| {
                let race = heap.extension_state::<Race>("github");
                let inject = heap.extension_state::<Phase>("github");
                Ok(Box::new(move |ctx| {
                    let checkpoint = |phase| {
                        if let Some(race) = &race {
                            race.checkpoint(phase);
                        } else if inject.as_deref() == Some(&phase) {
                            ctx.cancel();
                        }
                    };
                    ctx.work(2)?;
                    ctx.transferred(3)?;
                    checkpoint(Phase::Working);
                    ctx.work(1)?;
                    let result = success(SendableValue::String("[]".into()));
                    checkpoint(Phase::Constructed);
                    Ok(result)
                }))
            }),
        },
        ExtensionBuiltin {
            name: "test_winner",
            signature: BuiltinTypeSignature {
                vars: &[],
                ty: "unit -> int",
            },
            func: ExtensionFn::Sync(|_, heap| {
                let race = heap.extension_state::<Race>("github").unwrap();
                race.winner
                    .lock()
                    .unwrap()
                    .recv_timeout(WAIT)
                    .map_err(|e| e.to_string())?;
                Ok(Value::Int(1))
            }),
        },
    ],
};

fn compile(source: &str) -> CompiledProgram {
    let tokens = Lexer::new(source, 0).tokenize().unwrap();
    let options = ModuleLoaderOptions {
        extensions: Extension::compile_surface(&[&MOCK]),
        ..crate::test_support::hermetic_loader_options()
    };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("inline.hml");
    Compiler::compile_file_with_options(
        Parser::new(tokens).parse_program().unwrap(),
        &path,
        options,
    )
    .unwrap()
    .0
}

fn mock_vm(program: CompiledProgram, state: ExtensionState) -> crate::vm::VM {
    let host = NativeHost::Trusted {
        max_live_calls: 2,
        max_calls: 2,
    };
    let mut vm = VMBuilder::new_with_host(program, host)
        .with_all()
        .with_extension(&MOCK, &toml::Value::Table(Default::default()))
        .unwrap()
        .build();
    vm.heap.set_extension_state("github", state);
    vm
}

fn run(vm: crate::vm::VM, threaded: bool) -> Option<ProcessFailure> {
    if threaded {
        let runtime = ThreadedRuntime::new(2);
        let root = runtime.spawn_root_vm(vm);
        runtime.run_to_completion().unwrap();
        runtime.check_invariants().unwrap();
        runtime.failure(root)
    } else {
        let mut runtime = Runtime::new();
        let root = runtime.spawn_root_vm(vm);
        runtime.run_to_completion().unwrap();
        match runtime.get_status(root) {
            Some(ProcessStatus::Failed(e)) => Some(e.clone()),
            Some(ProcessStatus::Done) => None,
            other => panic!("unexpected root: {other:?}"),
        }
    }
}

#[cfg(feature = "builtin-testing")]
#[test]
fn delivered_provider_value_survives_heap_pressure() {
    let program = compile(
        r#"import Std.Result
import Std.Testing
val held = github_issue_list "repo"
fun churn n acc = if n = 0 then acc else churn (n - 1) [n]
val _ = Testing.equal (churn 5000 []) [1] "allocation pressure"
val _ = Testing.equal (Result.unwrap_or "lost" held) "[]" "rooted result""#,
    );
    for threaded in [false, true] {
        let mut vm = mock_vm(program.clone(), Arc::new(Phase::Completed));
        vm.set_max_heap(1200);
        assert_eq!(run(vm, threaded), None);
    }
}

#[test]
fn cooperative_cancellation_is_terminal_inline_and_on_pool() {
    let program = compile(
        r#"import Std.Result
val _ = github_issue_list "repo""#,
    );
    // Three measured bytes. No result or diagnostic may be counted again.
    for (phase, limit, expected, work, bytes) in [
        (Phase::Queued, 3, Some("provider deadline exceeded"), 0, 0),
        (Phase::Working, 3, Some("provider cancelled"), 2, 3),
        (Phase::Constructed, 3, Some("provider cancelled"), 3, 3),
        (Phase::Completed, 2, Some("max_io_bytes exceeded"), 2, 2),
        (Phase::Completed, 3, None, 3, 3),
        (Phase::Completed, 4, None, 3, 3),
    ] {
        for threaded in [false, true] {
            let mut vm = mock_vm(program.clone(), Arc::new(phase));
            vm.set_max_io_bytes(limit);
            if phase == Phase::Queued {
                let mut limits = vm.io_limits();
                limits.exec_timeout = Duration::ZERO;
                vm.set_io_limits(limits);
            }
            let usage = vm.heap.provider_usage.clone();
            let io = vm.heap.io_budget().unwrap().clone();
            let failure = run(vm, threaded);
            assert_eq!(
                failure,
                expected.map(|e| ProcessFailure::RuntimeError(e.into())),
                "{phase:?} limit={limit} threaded={threaded}"
            );
            assert_eq!(io.used(), bytes);
            assert_eq!(usage.io.used(), bytes);
            assert_eq!(usage.work.used(), work);
        }
    }
}

#[cfg(all(feature = "builtin-process", feature = "builtin-testing"))]
#[test]
fn threaded_sibling_cancels_provider_before_during_and_after_work() {
    let source = r#"import Std.Fiber
import Std.Result
import Std.Testing
val result = Fiber.first ((fn () => let val _ = github_issue_list "repo" in 0 end), (fn () => test_winner ()))
val _ = Testing.equal (Result.unwrap_or 0 result) 1 "winning sibling""#;
    let program = compile(source);
    for phase in [
        Phase::Queued,
        Phase::Working,
        Phase::Constructed,
        Phase::Completed,
    ] {
        let (ready, winner) = mpsc::channel();
        let (cancelled, resume) = mpsc::channel();
        let (request, incoming) = mpsc::channel();
        let race = Arc::new(Race {
            phase,
            ready,
            winner: Mutex::new(winner),
            cancelled,
            resume: Mutex::new(resume),
            request,
        });
        let vm = mock_vm(program.clone(), race.clone());
        let runtime = ThreadedRuntime::new(2).with_io_backend(race.clone());
        let root = runtime.spawn_root_vm(vm);
        let worker = std::thread::spawn(move || {
            let IoRequest::Extension(job) = incoming.recv_timeout(WAIT).unwrap() else {
                panic!("expected provider")
            };
            race.checkpoint(Phase::Queued);
            let result = job.run();
            race.checkpoint(Phase::Completed);
            assert_eq!(job.context.check().unwrap_err(), "provider cancelled");
            assert_eq!(
                job.context.usage.io.used(),
                if phase == Phase::Queued { 0 } else { 3 }
            );
            match phase {
                Phase::Queued => assert!(result.is_err()),
                Phase::Working | Phase::Constructed => {
                    assert_eq!(result.unwrap_err(), "provider cancelled")
                }
                Phase::Completed => assert!(result.is_ok()),
            }
            assert_eq!(
                job.context.usage.work.used(),
                match phase {
                    Phase::Queued => 0,
                    Phase::Working => 2,
                    _ => 3,
                }
            );
        });
        runtime.run_to_completion().unwrap();
        assert_eq!(runtime.failure(root), None);
        worker.join().unwrap();
        runtime.check_invariants().unwrap();
    }
}
