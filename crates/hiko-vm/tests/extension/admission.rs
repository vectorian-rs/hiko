use super::*;
use hiko_vm::builder::VMBuilder;
use hiko_vm::config::GeneratedProgram;
use hiko_vm::extension::NativeHost;
use hiko_vm::io_backend::{IoBackend, IoRequest, IoResult, IoToken, ThreadPoolIoBackend};
use hiko_vm::vm::{RunResult, VM};
use std::sync::{Mutex, atomic::AtomicUsize, mpsc};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(10);
const SYNC: &str = r#"val _ = test_greet "go""#;
const ASYNC: &str = r#"val _ = test_shout "go""#;

#[derive(Default)]
struct Probe {
    entered: AtomicUsize,
    jobs: AtomicUsize,
    gate: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
}

impl Probe {
    fn block_next(&self) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (started, wait) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        *self.gate.lock().unwrap() = Some((started, resume));
        (wait, release)
    }

    fn wait_if_blocked(&self) {
        let gate = self.gate.lock().unwrap().take();
        if let Some((started, resume)) = gate {
            started.send(()).unwrap();
            resume.recv_timeout(WAIT).unwrap();
        }
    }
}

fn enter(heap: &Heap) -> Arc<Probe> {
    let probe = heap.extension_state::<Probe>("test").unwrap();
    probe.entered.fetch_add(1, Ordering::SeqCst);
    probe
}

static METER: Extension = Extension {
    configure: |_| Ok(Arc::new(Probe::default())),
    builtins: &[
        ExtensionBuiltin {
            func: ExtensionFn::Sync(|args, heap| {
                enter(heap).wait_if_blocked();
                if string_arg(args, heap)? == "error" {
                    return Err("sync failed".into());
                }
                Ok(args[0])
            }),
            ..TEST.builtins[0]
        },
        ExtensionBuiltin {
            func: ExtensionFn::Async(|args, heap| {
                let probe = enter(heap);
                let text = string_arg(args, heap)?;
                if text == "prepare" {
                    return Err("prepare failed".into());
                }
                Ok(Box::new(move |_| {
                    probe.jobs.fetch_add(1, Ordering::SeqCst);
                    probe.wait_if_blocked();
                    if text == "error" {
                        return Err("job failed".into());
                    }
                    Ok(SendableValue::String(text.into()))
                }))
            }),
            ..TEST.builtins[3]
        },
    ],
    ..TEST
};

fn machine(source: &str, live: u64, calls: u64) -> (VM, Arc<Probe>) {
    let config = config(CONFIGURED);
    let program = compile(source, &config).unwrap();
    let host = NativeHost::Trusted {
        max_live_calls: live,
        max_calls: calls,
    };
    let vm = config
        .build_vm_with_extensions(program, &[&METER], host)
        .unwrap();
    let probe = vm.heap().extension_state("test").unwrap();
    (vm, probe)
}

static CONFIGURED_COUNT: AtomicUsize = AtomicUsize::new(0);
pub(super) static DENIED: Extension = Extension {
    configure: |_| {
        CONFIGURED_COUNT.fetch_add(1, Ordering::SeqCst);
        Ok(Arc::new(()))
    },
    ..METER
};
pub(super) fn validate(table: &toml::Value) -> Result<(), String> {
    if table.get("unknown").is_some() {
        return Err("unknown key".into());
    }
    Ok(())
}
hiko_vm::export_provider!(NESTED_EXPORT, DENIED, validate, []);

#[test]
fn registration_distinguishes_sync_and_async_with_the_same_signature() {
    assert!(DENIED_EXPORT.builtin_registrations().eq([
        ("test_greet", &[][..], "string -> string", false),
        ("test_shout", &[][..], "string -> string", true),
    ]));
}

#[test]
fn generation_refuses_a_nested_export() {
    let error = config(CONFIGURED)
        .to_rust_source_for(GeneratedProgram::ScriptArgument, &[&NESTED_EXPORT], TRUSTED)
        .err();
    assert!(error.is_some_and(|e| e.contains("invalid host registration")));
}

#[test]
fn non_table_entries_do_not_enable_providers() {
    let scalar = config("[extensions]\ntest = true");
    let error = scalar
        .to_rust_source_for(GeneratedProgram::ScriptArgument, &[&DENIED_EXPORT], TRUSTED)
        .err();
    assert!(error.is_some_and(|e| e.contains("extensions.test: expected a table")));
    assert!(scalar.configured_extensions(&[&DENIED]).is_err());
}

#[test]
fn builder_requires_a_table_before_configure() {
    static STRICT: Extension = Extension {
        configure: |_| panic!("scalar reached configure"),
        ..METER
    };
    let program = compile(SYNC, &config(CONFIGURED)).unwrap();
    let scalar = toml::Value::Boolean(true);
    let denied = VMBuilder::new(program.clone())
        .with_extension(&STRICT, &scalar)
        .err();
    assert!(denied.is_some_and(|e| e.contains("trusted Rust host")));
    assert!(DENIED_EXPORT.validate_table(TRUSTED, &scalar).is_err());
    let error = VMBuilder::new_with_host(program, TRUSTED)
        .with_extension(&STRICT, &scalar)
        .err();
    assert_eq!(error.as_deref(), Some("extensions.test: expected a table"));
}

#[test]
fn builder_checks_new_declarations_alone_and_against_prior_extensions() {
    static OTHER: Extension = Extension {
        name: "other",
        types: &[],
        builtins: &[],
        modules: &[("Other.Main", "val x = 1")],
        requires: &[],
        configure: |_| Ok(Arc::new(())),
    };
    static COLLISION: Extension = Extension {
        modules: &[("Test.Other", "val x = 1")],
        ..OTHER
    };
    static FOREIGN_TYPE: Extension = Extension {
        // The combined basis knows test_counter, but this owner does not.
        builtins: &[TEST.builtins[1]],
        ..OTHER
    };
    static INVALID: Extension = Extension {
        modules: &[("Other.Main", "val x =")],
        ..OTHER
    };
    let policy = config(CONFIGURED);
    let table = &policy.extensions["test"];
    let program = compile(SYNC, &policy).unwrap();
    let builder = || {
        VMBuilder::new_with_host(program.clone(), TRUSTED)
            .with_extension(&METER, table)
            .unwrap()
    };
    builder().with_extension(&OTHER, table).unwrap();
    for (next, message) in [
        (&METER, "duplicate extension"),
        (&COLLISION, "package name Test collides"),
        (&FOREIGN_TYPE, "invalid type"),
        (&INVALID, "parse error"),
    ] {
        let error = Extension::validate_linked(&[&METER, next]).unwrap_err();
        assert!(error.contains(message), "{error}");
        assert_eq!(builder().with_extension(next, table).err(), Some(error));
    }
}

#[test]
fn builtin_slots_do_not_wrap() {
    let program = compile(SYNC, &config(CONFIGURED)).unwrap();
    let mut vm = VMBuilder::new_with_host(program, TRUSTED).build();
    for _ in 0..u16::MAX {
        vm.register_builtin("host", |_, _| Ok(Value::Unit)).unwrap();
    }
    vm.register_builtin("test_greet", |args, _| Ok(args[0]))
        .unwrap();
    assert!(
        vm.register_builtin("test_greet", |_, _| panic!("replaced"))
            .is_err()
    );
    assert!(
        vm.register_async_builtin("test_greet", |_, _| unreachable!())
            .is_err()
    );
    vm.run().unwrap();
}

#[test]
fn linked_builtin_slots_do_not_wrap() {
    // Reject the size before inspecting individual declarations.
    static OVERSIZED: Extension = Extension {
        builtins: &[METER.builtins[0]; u16::MAX as usize + 1],
        ..METER
    };
    let error = Extension::validate_linked(&[&OVERSIZED]).unwrap_err();
    assert!(error.contains("too many builtins"), "{error}");
}

#[test]
fn builder_reserves_core_and_extension_slots_in_either_order() {
    let policy = config(CONFIGURED);
    let program = compile(SYNC, &policy).unwrap();
    let table = &policy.extensions["test"];
    let capacity = usize::from(u16::MAX) + 1 - hiko_builtin_meta::all_builtin_count();
    for first in [false, true] {
        let mut builder = VMBuilder::new_with_host(program.clone(), TRUSTED);
        if first {
            builder = builder.with_extension(&METER, table).unwrap();
        }
        for _ in 0..capacity - METER.builtins.len() {
            builder = builder.register("host", |_, _| Ok(Value::Unit)).unwrap();
        }
        if !first {
            builder = builder.with_extension(&METER, table).unwrap();
        }
        assert!(builder.register("extra", |_, _| Ok(Value::Unit)).is_err());
    }
}

#[test]
fn default_host_refuses_before_configure_and_raw_registration() {
    let config = config(CONFIGURED);
    let program = compile(SYNC, &config).unwrap();
    let denied = NativeHost::default();
    let core_only = compile("val _ = ()", &config).unwrap();
    let missing = config.build_vm(core_only).err().unwrap();
    assert!(
        missing.contains("extension 'test' is not in this build"),
        "{missing}"
    );
    let err = config
        .build_vm_with_extensions(program.clone(), &[&DENIED], denied)
        .err()
        .unwrap();
    assert!(err.contains("trusted Rust host"), "{err}");
    assert!(
        VMBuilder::new(program.clone())
            .with_extension(&DENIED, &config.extensions["test"])
            .is_err()
    );
    assert_eq!(CONFIGURED_COUNT.load(Ordering::SeqCst), 0);
    for mode in [
        GeneratedProgram::ScriptArgument,
        GeneratedProgram::Sealed { script: true },
    ] {
        let malformed = RunConfig::from_toml("[extensions.test]\nunknown = 1").unwrap();
        for (host, expected) in [
            (denied, "trusted Rust host"),
            (TRUSTED, "extensions.test: unknown key"),
        ] {
            let error = malformed
                .to_rust_source_for(mode, &[&DENIED_EXPORT], host)
                .unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        let generated = config
            .to_rust_source_for(mode, &[&DENIED_EXPORT], TRUSTED)
            .unwrap();
        let mut core = config.clone();
        core.extensions.clear();
        let plain = core.to_rust_source_for(mode, &[], denied).unwrap();
        let registrations = |source: &str| {
            source
                .lines()
                .filter(|line| line.contains(".register_builtin_name("))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(registrations(&generated), registrations(&plain));
        let duplicate = [&DENIED_EXPORT, &DENIED_EXPORT];
        assert!(
            config
                .to_rust_source_for(mode, &duplicate, TRUSTED)
                .unwrap_err()
                .contains("duplicate extension")
        );
        assert!(
            config
                .to_rust_source_for(mode, &[&DENIED_EXPORT], denied)
                .unwrap_err()
                .contains("trusted Rust host")
        );
    }
    assert!(RunConfig::from_toml("[limits]\ntrusted = true").is_err());
    assert!(
        VMBuilder::new(program.clone())
            .register("test_greet", greet)
            .is_err()
    );
    let mut vm = VM::new(program);
    assert!(vm.register_builtin("test_greet", greet).is_err());
    assert!(vm.register_builtin_owned("exec".into(), greet).is_err());
    assert!(vm.register_async_builtin("test_shout", shout).is_err());
}

#[test]
fn raw_callbacks_and_child_table_copies_share_the_same_limits() {
    let config = config(CONFIGURED);
    let program = compile(&format!("{SYNC}\n{ASYNC}"), &config).unwrap();
    let host = NativeHost::Trusted {
        max_live_calls: 1,
        max_calls: 2,
    };
    let mut vm = VMBuilder::new_with_host(program, host)
        .register("test_greet", |args, _| Ok(args[0]))
        .unwrap()
        .build();
    vm.register_async_builtin("test_shout", shout).unwrap();
    let mut child = vm.create_child();
    child
        .register_builtin_owned("test_greet".into(), |args, _| Ok(args[0]))
        .unwrap();
    child.run().unwrap();
    assert!(vm.run().unwrap_err().message.contains("call budget"));
    assert_eq!(vm.heap().host_work_used(), 0);

    // with_all replaces earlier registrations, including native ones.
    let program = common::native::compile_native(
        "import __Builtin.Stdio\nval _ = BuiltinStdio.println \"hi\"",
    );
    let mut vm = VMBuilder::new_with_host(program.clone(), host)
        .register("println", |_, _| Err("raw println".into()))
        .unwrap()
        .with_all()
        .build();
    vm.enable_output_capture();
    vm.run().unwrap();

    // The raw function must not inherit special core dispatch from its name.
    let mut vm = VMBuilder::new_with_host(program, host).build();
    vm.register_builtin("println", |_, _| Err("raw println".into()))
        .unwrap();
    assert!(vm.run().unwrap_err().message.contains("raw println"));
    assert_eq!(vm.heap().host_work_used(), 1);
}

#[test]
fn policy_zero_host_work_refuses_before_entry() {
    let config = config(&format!("{CONFIGURED}[limits]\nmax_host_work = 0"));
    for source in [SYNC, ASYNC] {
        let program = compile(source, &config).unwrap();
        let mut vm = config
            .build_vm_with_extensions(program, &[&METER], TRUSTED)
            .unwrap();
        let probe = vm.heap().extension_state::<Probe>("test").unwrap();
        assert!(vm.run().unwrap_err().message.contains("host work"));
        assert_eq!(vm.heap().host_work_used(), 0);
        assert_eq!(probe.entered.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn refuses_before_entry_and_charges_once_per_call() {
    for source in [SYNC, ASYNC] {
        for (live, calls, work, expected) in [
            (0, 1, 1, "live call"),
            (1, 0, 1, "call budget"),
            (1, 1, 0, "host work"),
        ] {
            let (mut vm, probe) = machine(source, live, calls);
            vm.set_max_host_work(work);
            let error = vm.run().unwrap_err().message;
            assert!(error.contains(expected), "{error}");
            assert_eq!(probe.entered.load(Ordering::SeqCst), 0);
            assert_eq!(vm.heap().host_work_used(), 0);
        }
        let (mut vm, probe) = machine(&format!("{source}\n{source}"), 1, 1);
        assert!(vm.run().unwrap_err().message.contains("call budget"));
        assert_eq!(probe.entered.load(Ordering::SeqCst), 1);
        assert_eq!(
            probe.jobs.load(Ordering::SeqCst),
            usize::from(source == ASYNC)
        );
        if source == ASYNC {
            assert_eq!(
                vm.heap().io_bytes_used(),
                SendableValue::String("go".into()).estimated_bytes() as u64
            );
        }
    }
    let (mut vm, probe) = machine(&format!("{SYNC}\n{SYNC}"), 1, 2);
    vm.set_max_host_work(1);
    assert!(vm.run().unwrap_err().message.contains("host work"));
    assert_eq!(vm.heap().host_work_used(), 1);
    assert_eq!(probe.entered.load(Ordering::SeqCst), 1);
}

#[test]
fn errors_free_the_slot_but_not_work() {
    for (source, error) in [
        (SYNC.replace("go", "error"), "sync failed"),
        (ASYNC.replace("go", "prepare"), "prepare failed"),
        (ASYNC.replace("go", "error"), "job failed"),
    ] {
        let (parent, probe) = machine(&source, 1, 2);
        for expected in [error, error, "call budget"] {
            let mut child = parent.create_child();
            assert!(child.run().unwrap_err().message.contains(expected));
            assert_eq!(child.heap().host_work_used(), u64::from(expected == error));
        }
        assert_eq!(probe.entered.load(Ordering::SeqCst), 2);
    }
}

#[test]
fn concurrent_siblings_share_one_live_slot_and_cumulative_work() {
    let (mut vm, probe) = machine(SYNC, 1, 3);
    vm.set_max_host_work(2);
    let (started, release) = probe.block_next();
    let mut first = vm.create_child();
    let running = std::thread::spawn(move || first.run());
    started.recv_timeout(WAIT).unwrap();
    let refused = vm.create_child().run();
    release.send(()).unwrap();
    running.join().unwrap().unwrap();
    assert!(refused.unwrap_err().message.contains("live call"));
    vm.create_child().run().unwrap();
    assert!(vm.run().unwrap_err().message.contains("host work"));
    assert_eq!(probe.entered.load(Ordering::SeqCst), 2);
}

fn request(parent: &VM) -> IoRequest {
    let mut child = parent.create_child();
    child.set_async_io(true);
    let RunResult::Io(request) = child.run_slice(1000) else {
        panic!("expected extension job")
    };
    request // Drop the waiting process, not its job.
}

fn assert_child_refused(parent: &VM, expected: &str) {
    let error = parent.create_child().run().unwrap_err().message;
    assert!(error.contains(expected), "{error}");
}

#[test]
fn fuel_failure_abandons_a_vm_owned_job() {
    let (vm, probe) = machine(ASYNC, 1, 2);
    let mut pending = vm.create_child();
    pending.set_async_io(true);
    assert!(pending.run().unwrap_err().is_runtime_request());
    pending.set_fuel(0);
    assert!(matches!(pending.run_slice(1000), RunResult::Failed(_)));
    vm.create_child().run().unwrap();
    assert!(pending.take_runtime_request().is_none());
    assert_child_refused(&vm, "call budget");
    assert_eq!(probe.jobs.load(Ordering::SeqCst), 1);
}

#[test]
fn cancellation_abandons_a_vm_owned_job_but_keeps_debits() {
    for (calls, work, expected) in [(2, 3, "call budget"), (3, 2, "host work")] {
        let (mut vm, probe) = machine(ASYNC, 1, calls);
        vm.set_max_host_work(work);
        let mut cancelled = vm.create_child();
        cancelled.set_async_io(true);
        assert!(cancelled.run().unwrap_err().is_runtime_request());
        cancelled.request_cancellation();
        vm.create_child().run().unwrap();
        assert!(cancelled.take_runtime_request().is_none());
        assert_eq!(cancelled.run().unwrap_err().message, "cancelled");
        assert!(matches!(cancelled.run_slice(1000), RunResult::Cancelled));
        assert!(cancelled.take_runtime_request().is_none());
        assert_child_refused(&vm, expected);
        assert_eq!(probe.entered.load(Ordering::SeqCst), 2);
        assert_eq!(probe.jobs.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn prepared_run_installs_only_its_own_policy() {
    let mut policy = config(CONFIGURED);
    for prefix in ["hi ", "changed"] {
        policy.extensions.get_mut("test").unwrap()["prefix"] = prefix.into();
        let prepared = policy.prepare_extensions(LINKED, TRUSTED).unwrap();
        let vm = prepared
            .into_builder(compile(SYNC, &policy).unwrap())
            .build();
        assert_eq!(
            vm.heap()
                .extension_state::<Greeting>("test")
                .unwrap()
                .prefix,
            prefix
        );
    }
    policy.extensions.clear();
    let prepared = policy.prepare_extensions(LINKED, TRUSTED).unwrap();
    assert!(prepared.extensions().is_empty());
    let vm = prepared
        .into_builder(compile("val _ = ()", &policy).unwrap())
        .build();
    assert!(vm.heap().extension_state::<Greeting>("test").is_none());
}

#[test]
fn rejected_registration_abandons_retained_job_but_keeps_debits() {
    let mut backend = ThreadPoolIoBackend::with_max_threads(1, 1);
    backend.shutdown().unwrap();
    for (calls, work, expected) in [(2, 3, "call budget"), (3, 2, "host work")] {
        let (mut vm, probe) = machine(ASYNC, 1, calls);
        vm.set_max_host_work(work);
        let rejected = request(&vm);
        let error = backend.register(IoToken(1), rejected.clone()).unwrap_err();
        assert!(error.contains("shut down"), "{error}");
        vm.create_child().run().unwrap();
        assert_child_refused(&vm, expected);
        let IoRequest::Extension(job) = rejected else {
            unreachable!()
        };
        assert!(job.run().is_err());
        assert_eq!(probe.entered.load(Ordering::SeqCst), 2);
        assert_eq!(probe.jobs.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn queued_cancel_running_cancel_and_dropped_completion() {
    let (vm, probe) = machine(ASYNC, 2, 4);
    let (started, release) = probe.block_next();
    let backend = ThreadPoolIoBackend::with_max_threads(1, 1);
    let first = request(&vm);
    backend.register(IoToken(1), first.clone()).unwrap();
    started.recv_timeout(WAIT).unwrap();
    backend.cancel(IoToken(1));
    first.cancel_before_dispatch(); // lost the race to the worker
    let queued = request(&vm);
    backend.register(IoToken(2), queued.clone()).unwrap();
    let refused = vm.create_child().run();
    backend.cancel(IoToken(2));
    backend.cancel(IoToken(2));
    let replacement = request(&vm);
    let again = vm.create_child().run();
    release.send(()).unwrap();
    for result in [refused, again] {
        assert!(result.unwrap_err().message.contains("live call"));
    }
    let IoRequest::Extension(cancelled) = queued else {
        unreachable!()
    };
    assert!(cancelled.run().is_err());
    backend.wait_for_completions(WAIT);
    let completions = backend.poll();
    assert!(matches!(
        completions.as_slice(),
        [(IoToken(1), IoResult::Estimated { .. })]
    ));
    // Neither the retained request clone nor the unconsumed result holds a slot.
    let last = request(&vm);
    drop((last, replacement, completions, first));
    assert_child_refused(&vm, "call budget");
    assert_eq!(probe.entered.load(Ordering::SeqCst), 4);
    assert_eq!(probe.jobs.load(Ordering::SeqCst), 1);
}
