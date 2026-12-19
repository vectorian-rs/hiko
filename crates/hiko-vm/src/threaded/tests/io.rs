use std::sync::Arc;

use super::{compile, compile_reading, temp_path, with_ctx};
#[cfg(feature = "builtin-http")]
use crate::io_backend::ThreadPoolIoBackend;
use crate::io_backend::{IoBackend, IoResult, IoToken};
use crate::process::{Pid, Process, ProcessFailure, ProcessStatus};
use crate::threaded::io::handle_io_completion;
use crate::threaded::{ProcessTable, ThreadedRuntime};
use crate::vm::VM;
#[cfg(feature = "builtin-http")]
use hiko_compile::chunk::CompiledProgram;

fn ok_unit_io_result() -> IoResult {
    IoResult::Ok {
        value: crate::sendable::SendableValue::Unit,
        io_bytes: 0,
    }
}

#[test]
fn test_io_completion_removes_missing_waiter_registrations() {
    let table = ProcessTable::new();
    let pid = Pid(10);
    let token1 = IoToken(1);
    let token2 = IoToken(2);
    table.add_io_waiter(token1, pid, None);
    table.add_io_waiter(token2, pid, None);

    with_ctx(&table, |cx, _| {
        handle_io_completion(cx, token1, ok_unit_io_result())
    });

    assert!(!table.has_io_waiter(token1));
    assert!(!table.has_io_waiter(token2));
}

#[test]
fn test_io_completion_removes_non_blocked_waiter_registrations() {
    let table = ProcessTable::new();
    let pid = Pid(10);
    let token1 = IoToken(1);
    let token2 = IoToken(2);
    table.insert(Process::new(pid, VM::new(compile("val _ = ()")), None));
    table.add_io_waiter(token1, pid, None);
    table.add_io_waiter(token2, pid, None);

    with_ctx(&table, |cx, _| {
        handle_io_completion(cx, token1, ok_unit_io_result())
    });

    assert!(!table.has_io_waiter(token1));
    assert!(!table.has_io_waiter(token2));
    assert!(matches!(
        table
            .processes()
            .get(&pid)
            .map(|process| process.is_runnable()),
        Some(true)
    ));
}

#[test]
fn test_async_sleep() {
    // sleep builtin suspends the process via MockIoBackend (deterministic)
    let program = compile(
        "import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val _ = BuiltinTime.sleep 999999\n\
             val _ = BuiltinStdio.println \"after sleep\"",
    );
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["after sleep\n"]);
}

fn cancel_during_registration(request: crate::io_backend::IoRequest) {
    use crate::io_backend::{IoRequest, execute_io_request};
    use crate::sync::atomic::AtomicU64;
    use crate::threaded::{io::block_on_io, lifecycle::cancel_pid};

    // Cancel after the waiter check but before the backend knows the token.
    // Its cancel(unknown) is a no-op, and it can dispatch before register returns.
    struct DuringRegistration<'a>(&'a ProcessTable, Pid);
    impl IoBackend for DuringRegistration<'_> {
        fn register(&self, _: IoToken, request: IoRequest) -> Result<(), String> {
            with_ctx(self.0, |cx, pending| cancel_pid(cx, self.1, pending));
            let provider = matches!(&request, IoRequest::Extension(job)
                if crate::extension::provider::signature(&job.builtin).is_some());
            let result = execute_io_request(request);
            if provider {
                assert!(
                    matches!(result, IoResult::CountedErr { io_bytes: 0, .. }),
                    "{result:?}"
                );
            } else {
                assert!(
                    matches!(result, IoResult::Err(_) | IoResult::Upload(_)),
                    "{result:?}"
                );
            }
            Ok(())
        }
        fn poll(&self) -> Vec<(IoToken, IoResult)> {
            vec![]
        }
    }
    let table = ProcessTable::new();
    let pid = Pid(1);
    let process = Process::new(pid, VM::new(compile("val _ = ()")), None);
    with_ctx(&table, |cx, _| {
        let backend = DuringRegistration(&table, pid);
        let cx = crate::threaded::Ctx { io: &backend, ..cx };
        block_on_io(cx, process, request, &AtomicU64::new(1));
    });
}

#[test]
fn cancellation_during_registration_prevents_native_dispatch() {
    use crate::budget::{BudgetSlot, SharedBudget};
    use crate::extension::ExtensionJob;
    use crate::io_backend::IoRequest;

    let live = SharedBudget::new(1);
    for name in ["test", "github_issue_list", "aws_sqs_list_queues"] {
        let job = ExtensionJob::new(
            name.into(),
            Box::new(|_| panic!("started after cancellation")),
            BudgetSlot::acquire(&live).unwrap(),
            crate::extension::provider::JobContext::new(&crate::heap::Heap::new(), None),
        );
        cancel_during_registration(IoRequest::Extension(job.clone()));
        assert_eq!(live.used(), 0);
        assert!(job.run().is_err());
    }
}

#[cfg(feature = "builtin-http")]
#[test]
fn cancellation_during_registration_prevents_upload_dispatch() {
    use crate::budget::SharedBudget;
    use crate::io_backend::{HttpResponseFormat, IoRequest, UploadReservation};
    use crate::io_limits::HttpTimeouts;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let budget = SharedBudget::with_used(4, 4);
    let timeout = std::time::Duration::from_secs(1);
    cancel_during_registration(IoRequest::Http {
        method: "POST".into(),
        url: format!("http://{}/", listener.local_addr().unwrap())
            .parse()
            .unwrap(),
        headers: vec![],
        body: "data".into(),
        reservation: Some(UploadReservation::new(Some(budget.clone()), 4)),
        format: HttpResponseFormat::Text,
        max_response: crate::heap::Heap::new().http_response_limit(),
        timeouts: HttpTimeouts {
            connect: timeout,
            global: timeout,
        },
    });
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert_eq!(budget.remaining(), 4);
}

#[cfg(all(unix, feature = "builtin-exec"))]
#[test]
fn cancellation_during_registration_prevents_exec_dispatch() {
    let program = compile(
        r#"import __Builtin.Exec
val _ = BuiltinExec.exec ("/bin/echo", [])"#,
    );
    let mut vm = crate::builder::VMBuilder::new(program)
        .with_all()
        .with_exec(crate::builder::ExecPolicy {
            allowed: vec!["/bin/echo".into()],
            rules: vec![],
        })
        .build();
    vm.set_async_io(true);
    let crate::vm::RunResult::Io(request) = vm.run_slice(10_000) else {
        panic!("expected exec")
    };
    cancel_during_registration(request);
}

#[test]
fn cancelled_native_child_drops_late_completion_without_refunding_admission() {
    check_cancelled_job("test");
}

#[test]
fn cancelled_provider_rejects_late_outcome_and_holds_slot_until_exit() {
    check_cancelled_job("github_issue_list");
    check_cancelled_job("aws_sqs_list_queues");
}

fn check_cancelled_job(name: &'static str) {
    use crate::extension::{ExtensionJob, NativeHost};
    use crate::io_backend::{IoRequest, execute_io_request};
    use crate::sync::atomic::AtomicU64;
    use crate::threaded::{io::block_on_io, lifecycle::cancel_pid};
    use std::sync::mpsc;

    // Unlike the pool this backend returns a completion even after cancellation.
    struct Late(mpsc::Sender<(IoToken, IoRequest)>);
    impl IoBackend for Late {
        fn register(&self, token: IoToken, request: IoRequest) -> Result<(), String> {
            self.0.send((token, request)).unwrap();
            Ok(())
        }
        fn poll(&self) -> Vec<(IoToken, IoResult)> {
            vec![]
        }
    }
    let (tx, rx) = mpsc::channel();
    let runtime = ThreadedRuntime::new(1).with_io_backend(Arc::new(Late(tx)));
    let cx = runtime.ctx();
    let budgets = NativeHost::Trusted {
        max_live_calls: 1,
        max_calls: 2,
    }
    .budgets()
    .unwrap();
    let mut parent = VM::new(compile("val _ = ()"));
    parent.set_max_host_work(3);
    let mut sibling = parent.create_child();
    let mut child = parent.create_child();
    let root = runtime.spawn_root_vm(parent);
    let pid = runtime.new_pid();
    let (entered, started) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let job = ExtensionJob::new(
        name.into(),
        Box::new(move |ctx| {
            use crate::sendable::SendableValue as S;
            entered.send(()).unwrap();
            wait.recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
            let payload = match name {
                "github_issue_list" => S::String("[]".into()),
                "aws_sqs_list_queues" => S::List(vec![]),
                _ => return Ok(S::Unit),
            };
            assert!(ctx.work(1).is_err());
            Ok(S::Data {
                tag: hiko_builtin_meta::RESULT_OK_TAG,
                fields: vec![payload],
            })
        }),
        budgets.admit(&mut child.heap).unwrap(),
        crate::extension::provider::JobContext::new(&child.heap, None),
    );
    cx.table.insert(Process::new(pid, child, Some(root)));
    let process = cx.table.take_runnable(pid).unwrap();
    block_on_io(cx, process, IoRequest::Extension(job), &AtomicU64::new(1));
    let (token, request) = rx.try_recv().unwrap();
    let worker = std::thread::spawn(move || execute_io_request(request));
    started
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    let mut pending = Vec::new();
    cancel_pid(cx, pid, &mut pending);
    super::drain_terminations(cx, &mut pending);
    assert!(!cx.table.has_io_waiter(token));
    assert!(!cx.table.is_live(pid));
    assert!(matches!(budgets.admit(&mut sibling.heap), Err(e) if e.contains("live call")));
    release.send(()).unwrap();
    let result = worker.join().unwrap();
    if name == "test" {
        assert!(matches!(result, IoResult::Estimated { .. }));
    } else {
        assert!(
            matches!(&result, IoResult::CountedErr { message, io_bytes: 0 } if message == "provider cancelled"),
            "{result:?}"
        );
    }
    drop(budgets.admit(&mut sibling.heap).unwrap());
    handle_io_completion(cx, token, result);
    assert!(!cx.table.processes().contains_key(&pid));
    assert!(matches!(budgets.admit(&mut sibling.heap), Err(e) if e.contains("call budget")));
    assert_eq!(sibling.heap.host_work_budget().unwrap().used(), 2);
}

#[derive(Default)]
struct FailingIoBackend(std::sync::atomic::AtomicUsize);

impl IoBackend for FailingIoBackend {
    fn register(
        &self,
        _token: crate::io_backend::IoToken,
        _request: crate::io_backend::IoRequest,
    ) -> Result<(), String> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Err("backend offline".into())
    }

    fn poll(&self) -> Vec<(crate::io_backend::IoToken, crate::io_backend::IoResult)> {
        Vec::new()
    }
}

#[test]
fn test_threaded_io_register_failure_fails_process() {
    let program = compile("import __Builtin.Time\nval _ = BuiltinTime.sleep 1");
    let backend = Arc::new(FailingIoBackend::default());
    let runtime = ThreadedRuntime::new(1).with_io_backend(backend.clone());
    let pid = runtime.spawn_root(program);

    runtime.run_to_completion().unwrap();
    assert_eq!(backend.0.load(std::sync::atomic::Ordering::Relaxed), 1);
    let process = runtime.table.processes().get(&pid).unwrap();
    match &process.status {
        ProcessStatus::Failed(ProcessFailure::RuntimeError(message)) => {
            assert!(message.contains("backend offline"));
        }
        other => panic!("expected backend failure, got {other:?}"),
    }
    assert!(!runtime.table.has_io_waiters());
}

#[test]
fn denied_std_write_neither_dispatches_nor_changes_the_file() {
    let root = temp_path("write-root");
    let outside = temp_path("outside.txt");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(&outside, "original").unwrap();
    let program = compile_reading(&format!(
        "import Std.Filesystem\nval _ = Filesystem.write_text {:?} \"changed\"",
        outside.to_string_lossy()
    ));
    let make_vm = || {
        let mut vm = VM::new(program.clone());
        vm.set_fs_root(root.to_string_lossy().into_owned());
        vm
    };
    make_vm().run().unwrap_err();
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "original");
    let backend = Arc::new(FailingIoBackend::default());
    let runtime = ThreadedRuntime::new(1).with_io_backend(backend.clone());
    let pid = runtime.spawn_root_vm(make_vm());
    runtime.run_to_completion().unwrap();
    assert!(matches!(
        runtime.table.processes().get(&pid).unwrap().status,
        ProcessStatus::Failed(ProcessFailure::RuntimeError(_))
    ));
    assert_eq!(backend.0.load(std::sync::atomic::Ordering::Relaxed), 0);
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "original");
    std::fs::remove_file(outside).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn test_mock_backend_concurrent_sleep() {
    // Two child processes sleeping via MockIoBackend (instant, deterministic)
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val a = BuiltinFiber.spawn (fn () => BuiltinTime.sleep 999999)\n\
             val b = BuiltinFiber.spawn (fn () => BuiltinTime.sleep 999999)\n\
             val _ = BuiltinFiber.await a\n\
             val _ = BuiltinFiber.await b\n\
             val _ = BuiltinStdio.println \"both done\"",
    );
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["both done\n"]);
}

#[test]
fn test_async_read_file() {
    // read_file should work asynchronously in threaded runtime
    let path = temp_path("async-read-file");
    let path_str = path.to_string_lossy();
    let program = compile_reading(&format!(
        "import Std.Filesystem\n\
             import Std.Stdio\n\
             val _ = Filesystem.write_text \"{path_str}\" \"hello async\"\n\
             val contents = Filesystem.read_text \"{path_str}\"\n\
             val _ = Stdio.println (Result.unwrap_or \"err\" contents)\n\
             val _ = Filesystem.remove \"{path_str}\"",
    ));
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["hello async\n"]);
}

#[test]
fn test_async_read_file_respects_io_limit() {
    let root = temp_path("async-read-file-io-limit");
    let data = root.join("data.txt");
    let root_str = root.to_string_lossy();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&data, "hello").unwrap();

    let program =
        compile("import __Builtin.Filesystem\nval _ = BuiltinFilesystem.read_text \"data.txt\"");
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.new_pid();
    let mut vm = VM::new(program);
    vm.enable_output_capture();
    vm.set_async_io(true);
    vm.set_fs_root(root_str.to_string());
    vm.set_max_io_bytes(4);
    let process = Process::new(pid, vm, None);
    runtime.table.insert(process);
    runtime.scheduler.enqueue(pid);

    runtime.run_to_completion().unwrap();

    let process = runtime
        .table
        .processes()
        .get(&pid)
        .expect("root process missing");
    match &process.status {
        ProcessStatus::Failed(ProcessFailure::RuntimeError(message)) => {
            assert!(message.starts_with("io limit exceeded:"));
        }
        other => panic!("expected io limit failure, got {other:?}"),
    }

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn test_async_read_file_with_fs_root() {
    // Async read_file should use the validated path, not the raw input
    let root = temp_path("async-root-test");
    let data = root.join("data.txt");
    let data_str = data.to_string_lossy();
    let root_str = root.to_string_lossy();
    let program = compile_reading(&format!(
        "import Std.Filesystem\n\
             import Std.Stdio\n\
             val _ = Filesystem.write_text \"{data_str}\" \"rooted\"\n\
             val contents = Filesystem.read_text \"data.txt\"\n\
             val _ = Stdio.println (Result.unwrap_or \"err\" contents)\n\
             val _ = Filesystem.remove \"{data_str}\"",
    ));
    // Set up the directory
    let _ = std::fs::create_dir_all(&root);
    let _ = std::fs::write(&data, "rooted");

    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.new_pid();
    let mut vm = VM::new(program);
    vm.enable_output_capture();
    vm.set_async_io(true);
    vm.set_fs_root(root_str.to_string());
    let process = Process::new(pid, vm, None);
    runtime.table.insert(process);
    runtime.scheduler.enqueue(pid);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["rooted\n"]);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn test_child_process_keeps_parent_fs_root() {
    // A child uses the parent's filesystem policy and its open directory
    // capabilities: a path inside the root works, one outside does not.
    let root = temp_path("child-root-test");
    let _ = std::fs::create_dir_all(&root);
    let _ = std::fs::write(root.join("data.txt"), "rooted");
    let outside = temp_path("child-root-outside.txt");
    let _ = std::fs::write(&outside, "secret");
    let run = |source: &str| {
        let runtime = ThreadedRuntime::new(2);
        let pid = runtime.new_pid();
        let mut vm = VM::new(compile_reading(source));
        vm.enable_output_capture();
        vm.set_async_io(true);
        vm.set_fs_root(root.to_string_lossy().to_string());
        runtime.table.insert(Process::new(pid, vm, None));
        runtime.scheduler.enqueue(pid);
        let result = runtime.run_to_completion();
        let failed = result.is_err()
            || runtime
                .table
                .processes()
                .iter()
                .any(|p| matches!(p.status, ProcessStatus::Failed(_)));
        (runtime.table.get_output(pid), failed)
    };

    let (output, failed) = run("import Std.Fiber\n\
             import Std.Filesystem\n\
             import Std.Stdio\n\
             val child = Fiber.spawn (fn () => Filesystem.read_text \"data.txt\")\n\
             val _ = Stdio.println (Result.unwrap_or \"err\" (Fiber.join_or_fail child))");
    assert!(!failed);
    assert_eq!(output, vec!["rooted\n"]);

    let (output, failed) = run(&format!(
        "import Std.Fiber\n\
             import Std.Filesystem\n\
             import Std.Stdio\n\
             val child = Fiber.spawn (fn () => Filesystem.read_text \"{}\")\n\
             val _ = Stdio.println (Result.unwrap_or \"err\" (Fiber.join_or_fail child))",
        outside.to_string_lossy()
    ));
    assert!(failed, "reading outside the root must fail in a child");
    assert!(output.is_empty(), "got {output:?}");

    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_file(outside);
}

/// Local HTTP server that answers every request with `body` after
/// `delay`, handling each connection on its own thread.
#[cfg(feature = "builtin-http")]
fn delayed_http_server(delay: std::time::Duration, body: &'static str) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            std::thread::spawn(move || {
                let mut request = [0u8; 1024];
                let _ = stream.read(&mut request);
                std::thread::sleep(delay);
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    format!("http://{addr}/")
}

/// Program for the pool-fairness tests: `slow_count` requests to
/// `slow_url`, then a `sleep 10` and one request to `fast_url`, each of
/// which prints how long it took in milliseconds.
#[cfg(feature = "builtin-http")]
fn pool_fairness_program(slow_url: &str, slow_count: usize, fast_url: &str) -> CompiledProgram {
    let slows = (0..slow_count)
        .map(|_| format!("BuiltinFiber.spawn (fn () => BuiltinHttp.get {slow_url:?})"))
        .collect::<Vec<_>>()
        .join(", ");
    compile(&format!(
        "import __Builtin.Fiber\n\
             import __Builtin.Http\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             val slows = [{slows}]\n\
             val sleeper = BuiltinFiber.spawn (fn () =>\n\
               let val a = BuiltinTime.monotonic_ms () val _ = BuiltinTime.sleep 10 in BuiltinTime.monotonic_ms () - a end)\n\
             val fast = BuiltinFiber.spawn (fn () =>\n\
               let val a = BuiltinTime.monotonic_ms () val _ = BuiltinHttp.get {fast_url:?} in BuiltinTime.monotonic_ms () - a end)\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string (BuiltinFiber.await sleeper))\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string (BuiltinFiber.await fast))"
    ))
}

#[cfg(feature = "builtin-http")]
fn http_test_vm(program: CompiledProgram) -> crate::builder::VMBuilder {
    crate::builder::VMBuilder::new(program)
        .with_core()
        .register_builtin_name("spawn")
        .register_builtin_name("await_process")
        // `import __Builtin.Http` aliases every member, so the raw
        // globals must exist even though only `http_get` is called
        // (and only it gets an allowed host).
        .register_builtin_name("http")
        .register_builtin_name("http_json")
        .register_builtin_name("http_msgpack")
        .register_builtin_name("http_bytes")
        .allow_http_builtin("http_get", vec!["127.0.0.1".to_string()])
}

#[cfg(feature = "builtin-http")]
#[test]
fn test_slow_io_does_not_delay_sleep_or_fast_requests() {
    let slow_url = delayed_http_server(std::time::Duration::from_secs(2), "slow");
    let fast_url = delayed_http_server(std::time::Duration::ZERO, "fast");
    let vm = http_test_vm(pool_fairness_program(&slow_url, 8, &fast_url)).build();
    let runtime = ThreadedRuntime::new(1).with_io_backend(Arc::new(ThreadPoolIoBackend::new(4)));
    let pid = runtime.spawn_root_vm(vm);
    runtime.run_to_completion().unwrap();

    let output = runtime.table.get_output(pid);
    let sleep_ms: u64 = output[0].trim().parse().unwrap();
    let fast_ms: u64 = output[1].trim().parse().unwrap();
    eprintln!("sleep 10 took {sleep_ms}ms, fast request took {fast_ms}ms");
    // Blocked behind the slow requests, either would take 2,000ms. The
    // bounds leave room for slow, shared CI runners (a macOS runner took
    // 77ms for the sleep) without hiding that.
    assert!(sleep_ms <= 500, "sleep 10 took {sleep_ms}ms");
    assert!(fast_ms <= 500, "fast request took {fast_ms}ms");
}

/// `count` spawned `http_get url` children, then await each one's result
/// so a failed child does not fail the root.
#[cfg(feature = "builtin-http")]
fn spawn_and_join_program(
    url: &str,
    count: usize,
    prelude: &str,
    epilogue: &str,
) -> CompiledProgram {
    let mut source = String::from(
        "import __Builtin.Fiber\n\
             import __Builtin.Http\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n",
    );
    source.push_str(prelude);
    for i in 0..count {
        source.push_str(&format!(
            "val c{i} = BuiltinFiber.spawn (fn () => BuiltinHttp.get {url:?})\n"
        ));
    }
    for i in 0..count {
        source.push_str(&format!("val _ = BuiltinFiber.await_result c{i}\n"));
    }
    source.push_str(epilogue);
    compile(&source)
}

#[cfg(feature = "builtin-http")]
#[test]
fn test_http_timeout_counts_time_spent_queued() {
    // Two requests may run at once; four more queue behind 2s responses.
    // Every request must end within its 500ms timeout of being issued.
    let slow_url = delayed_http_server(std::time::Duration::from_secs(2), "slow");
    let program = spawn_and_join_program(&slow_url, 6, "", "");
    let vm = http_test_vm(program)
        .register_builtin_name("await_process_result")
        .http_timeout_ms(500)
        .max_concurrent_io(2)
        .build();
    let runtime = ThreadedRuntime::new(1).with_io_backend(Arc::new(ThreadPoolIoBackend::new(4)));
    let pid = runtime.spawn_root_vm(vm);

    let started = std::time::Instant::now();
    runtime.run_to_completion().unwrap();
    let elapsed = started.elapsed();

    assert!(runtime.failure(pid).is_none(), "{:?}", runtime.failure(pid));
    assert!(
        elapsed >= std::time::Duration::from_millis(450)
            && elapsed <= std::time::Duration::from_millis(800),
        "requests ended after {elapsed:?}"
    );
}

#[cfg(feature = "builtin-http")]
#[test]
fn test_process_tree_over_io_limit_waits_while_others_proceed() {
    let slow_url = delayed_http_server(std::time::Duration::from_millis(500), "slow");
    let fast_url = delayed_http_server(std::time::Duration::ZERO, "fast");

    // Tree A may run two requests at once, so its six take three rounds.
    let busy = spawn_and_join_program(
        &slow_url,
        6,
        "val t0 = BuiltinTime.monotonic_ms ()\n",
        "val _ = BuiltinStdio.println (BuiltinInt.to_string (BuiltinTime.monotonic_ms () - t0))",
    );
    let busy_vm = http_test_vm(busy)
        .register_builtin_name("await_process_result")
        .max_concurrent_io(2)
        .build();
    // Tree B starts its request once A's are queued.
    let other = compile(&format!(
        "import __Builtin.Http\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             val _ = BuiltinTime.sleep 100\n\
             val a = BuiltinTime.monotonic_ms ()\n\
             val _ = BuiltinHttp.get {fast_url:?}\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string (BuiltinTime.monotonic_ms () - a))"
    ));
    let other_vm = http_test_vm(other).build();

    let runtime = ThreadedRuntime::new(1).with_io_backend(Arc::new(ThreadPoolIoBackend::new(4)));
    let busy_pid = runtime.spawn_root_vm(busy_vm);
    let other_pid = runtime.spawn_root_vm(other_vm);
    runtime.run_to_completion().unwrap();

    let busy_ms: u64 = runtime.table.get_output(busy_pid)[0]
        .trim()
        .parse()
        .unwrap();
    let other_ms: u64 = runtime.table.get_output(other_pid)[0]
        .trim()
        .parse()
        .unwrap();
    assert!(
        busy_ms >= 1400,
        "tree A ran more than two at once: {busy_ms}ms"
    );
    assert!(other_ms <= 100, "tree B waited {other_ms}ms");
}

#[cfg(feature = "builtin-http")]
#[test]
fn test_http_timeout_does_not_block_other_processes() {
    // A server that accepts the connection and never answers.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(4));
        drop(stream);
    });

    // With one VM worker, the second process can only run before the
    // HTTP timeout if the pending request does not occupy that worker.
    let program = compile(&format!(
        "import __Builtin.Fiber\n\
             import __Builtin.Http\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             val t0 = BuiltinTime.monotonic_ms ()\n\
             val slow = BuiltinFiber.spawn (fn () => BuiltinHttp.get \"http://{addr}/\")\n\
             val counter = BuiltinFiber.spawn (fn () => BuiltinTime.monotonic_ms ())\n\
             val t_counter = BuiltinFiber.await counter\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string (t_counter - t0))\n\
             val _ = BuiltinFiber.await slow"
    ));
    let vm = crate::builder::VMBuilder::new(program)
        .with_core()
        .register_builtin_name("spawn")
        .register_builtin_name("await_process")
        // See `http_test_vm`: `import __Builtin.Http` needs every raw
        // http global defined, though only `http_get` is called.
        .register_builtin_name("http")
        .register_builtin_name("http_json")
        .register_builtin_name("http_msgpack")
        .register_builtin_name("http_bytes")
        .allow_http_builtin("http_get", vec!["127.0.0.1".to_string()])
        .http_timeout_ms(1000)
        .build();
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root_vm(vm);

    let started = std::time::Instant::now();
    runtime.run_to_completion().unwrap();
    let elapsed = started.elapsed();

    let failure = runtime
        .failure(pid)
        .expect("root fails when http_get times out");
    let failure = format!("{failure:?}");
    assert!(failure.contains("http_get: http: timeout"), "{failure}");
    assert!(
        elapsed >= std::time::Duration::from_millis(900)
            && elapsed <= std::time::Duration::from_secs(2),
        "timeout took {elapsed:?}"
    );
    let output = runtime.table.get_output(pid);
    let counter_ms: u64 = output[0].trim().parse().unwrap();
    assert!(counter_ms < 900, "second process ran after {counter_ms}ms");
    server.join().unwrap();
}

#[test]
fn test_concurrent_async_http() {
    // Multiple spawned processes doing http_get via MockIoBackend
    let program = compile_reading(
        "import Std.Fiber\n\
             import Http.Client\n\
             import Std.Stdio\n\
             val a = Fiber.spawn (fn () => Client.get \"http://a.test\")\n\
             val b = Fiber.spawn (fn () => Client.get \"http://b.test\")\n\
             val c = Fiber.spawn (fn () => Client.get \"http://c.test\")\n\
             val body_a = case Fiber.join_or_fail a of Result.Ok (_, _, s) => s | Result.Err _ => \"error\"\n\
             val body_b = case Fiber.join_or_fail b of Result.Ok (_, _, s) => s | Result.Err _ => \"error\"\n\
             val body_c = case Fiber.join_or_fail c of Result.Ok (_, _, s) => s | Result.Err _ => \"error\"\n\
             val _ = Stdio.println body_a\n\
             val _ = Stdio.println body_b\n\
             val _ = Stdio.println body_c",
    );
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output.len(), 3);
    assert!(output[0].contains("mock response from http://a.test"));
    assert!(output[1].contains("mock response from http://b.test"));
    assert!(output[2].contains("mock response from http://c.test"));
}

#[test]
fn test_mock_backend_sleep() {
    // MockIoBackend completes sleep immediately
    let program = compile(
        "import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val _ = BuiltinTime.sleep 999999\n\
             val _ = BuiltinStdio.println \"instant\"",
    );
    let runtime =
        ThreadedRuntime::new(1).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["instant\n"]);
}

#[test]
fn test_multiworker_concurrent_sleep() {
    // Multiple children sleeping concurrently with multiple workers
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Time\n\
             import __Builtin.Stdio\n\
             val a = BuiltinFiber.spawn (fn () => BuiltinTime.sleep 999999)\n\
             val b = BuiltinFiber.spawn (fn () => BuiltinTime.sleep 999999)\n\
             val c = BuiltinFiber.spawn (fn () => BuiltinTime.sleep 999999)\n\
             val _ = BuiltinFiber.await a\n\
             val _ = BuiltinFiber.await b\n\
             val _ = BuiltinFiber.await c\n\
             val _ = BuiltinStdio.println \"all done\"",
    );
    let runtime =
        ThreadedRuntime::new(4).with_io_backend(Arc::new(crate::io_backend::MockIoBackend::new()));
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["all done\n"]);
}
