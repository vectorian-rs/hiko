#![cfg(feature = "builtin-http")]

mod common;
#[path = "http_decode/depth.rs"]
mod depth;

use hiko_vm::sendable::{
    SENDABLE_BOUNDARY_BASE_HOST_WORK, SendableValue as S, host_work_for_sendable,
};
use hiko_vm::threaded::ThreadedRuntime;
use hiko_vm::vm::VM;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
enum Mode {
    Sync,
    Threaded,
}

fn request(
    mode: Mode,
    format: &str,
    body: &[u8],
    check: &str,
    configure: impl FnOnce(&mut VM),
) -> Result<(), String> {
    response(mode, format, body, check, 200, &[], configure)
}

fn response(
    mode: Mode,
    format: &str,
    body: &[u8],
    check: &str,
    status: u16,
    headers: &[u8],
    configure: impl FnOnce(&mut VM),
) -> Result<(), String> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let call = match format {
        "early" => format!(
            r#"Client.request ("POST", "http://{addr}/", [("Expect", "100-continue")], "data")"#
        ),
        "get" => format!("Client.get \"http://{addr}/\""),
        "text" => format!("Client.request (\"GET\", \"http://{addr}/\", [], \"\")"),
        _ => format!("Client.request_{format} (\"GET\", \"http://{addr}/\", [], \"\")"),
    };
    let source = format!("import Http.Client\nimport Std.Result\n{check}\nval _ = check ({call})");
    let mut vm = VM::new(common::compile_source_hermetic(&source));
    vm.set_http_allowed_hosts(vec!["127.0.0.1".into()]);
    vm.set_max_io_bytes(body.len() as u64);
    configure(&mut vm);
    let budget = vm.heap().io_budget().unwrap().clone();

    thread::scope(|scope| {
        let server = scope.spawn(move || serve(listener, body, status, headers));
        let result = run(mode, vm);
        if result.is_ok() {
            assert_eq!(budget.used(), body.len() as u64, "{mode:?} {format}");
        }
        // Report the VM's error before any server error it caused.
        result.and(
            server
                .join()
                .unwrap()
                .map_err(|e| format!("loopback server: {e}")),
        )
    })
}

fn run(mode: Mode, mut vm: VM) -> Result<(), String> {
    match mode {
        Mode::Sync => vm.run().map(|_| ()).map_err(|err| err.message),
        Mode::Threaded => {
            let runtime = ThreadedRuntime::new(1);
            let pid = runtime.spawn_root_vm(vm);
            runtime.run_to_completion().and_then(|_| {
                runtime
                    .failure(pid)
                    .map_or(Ok(()), |err| Err(err.to_string()))
            })
        }
    }
}

fn serve(listener: TcpListener, body: &[u8], status: u16, headers: &[u8]) -> std::io::Result<()> {
    // Bound the wait even if a regression prevents dispatch.
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(1));
            }
            Err(e) => return Err(e),
        }
    };
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    for line in BufReader::new(&stream).lines() {
        if line?.is_empty() {
            break;
        }
    }
    write!(stream, "HTTP/1.1 {status} Response\r\n")?;
    stream.write_all(headers)?;
    if !headers.starts_with(b"Content-Length:") {
        write!(stream, "Content-Length: {}\r\n", body.len())?;
    }
    stream.write_all(b"Connection: close\r\n\r\n")?;
    stream.write_all(body)
}

#[cfg(all(feature = "builtin-json", feature = "builtin-testing"))]
#[test]
fn decoded_responses_match_canonical_constructors() {
    // Hand-encode the map to retain duplicate keys and unsorted wire order.
    let cases: &[(&str, &[u8], &str)] = &[
        ("null", b"\xc0", "Json.JNull"),
        ("true", b"\xc3", "Json.JBool true"),
        ("-1", b"\xff", "Json.JInt (~1)"),
        ("1.0", b"\xca\x3f\x80\x00\x00", "Json.JFloat 1.0"),
        ("3.5", b"\xca\x40\x60\x00\x00", "Json.JFloat 3.5"),
        (r#""ok""#, b"\xa2ok", r#"Json.JStr "ok""#),
        (
            "[null,1]",
            b"\x92\xc0\x01",
            "Json.JArray [Json.JNull, Json.JInt 1]",
        ),
        (
            r#"{"z":1,"a":[],"z":2}"#,
            b"\x83\xa1z\x01\xa1a\x90\xa1z\x02",
            r#"Json.JObject [("a", Json.JArray []), ("z", Json.JInt 2)]"#,
        ),
        (
            "18446744073709551615",
            b"\xcf\xff\xff\xff\xff\xff\xff\xff\xff",
            "Json.JFloat 18446744073709551616.0",
        ),
        ("null", b"\xca\x7f\xc0\x00\x00", "Json.JNull"), // MessagePack NaN
    ];
    for &(json, msgpack, expected) in cases {
        for (format, body) in [("json", json.as_bytes()), ("msgpack", msgpack)] {
            let check = format!(
                r#"import Std.Json
                   import Std.Testing
                   fun check response = case response of
                     Result.Ok (200, headers, body) =>
                     let val _ = Testing.equal body ({expected}) "body"
                     in case Client.header_text "Content-Length" headers of
                         Result.Ok ["{}"] => () | _ => Testing.fail "headers" end
                    | _ => Testing.fail "response""#,
                body.len()
            );
            for mode in [Mode::Sync, Mode::Threaded] {
                request(mode, format, body, &check, |_| {})
                    .unwrap_or_else(|e| panic!("{mode:?} {format} {expected}: {e}"));
            }
        }
    }
}

const IGNORE: &str = "fun check _ = ()";

#[test]
fn header_helpers_and_one_http_leaf_need_no_peer_grant() {
    use hiko_vm::builder::VMBuilder;
    let source = "import Http.Client\nimport Std.Result\nval _ = Client.header_text \"x\" []\nval _ = Client.header_bytes \"x\" []";
    VMBuilder::new(common::compile_source_hermetic(source))
        .with_core()
        .build()
        .run()
        .unwrap();
    for (leaf, allowed) in [("http_json", true), ("http_bytes", false)] {
        let source = format!(
            r#"{source}
            val _ = Client.request_json ("GET", "invalid URI", [], "")"#
        );
        let result = VMBuilder::new(common::compile_source_hermetic(&source))
            .with_core()
            .allow_http_builtin(leaf, vec!["allowed.invalid".into()])
            .build()
            .run();
        assert_eq!(result.is_ok(), allowed, "{leaf}: {result:?}");
    }
}

#[test]
fn single_threaded_runtime_releases_rejected_upload() {
    let source = r#"import Http.Client
val _ = Client.request ("POST", "http://127.0.0.1/", [], "data")"#;
    let mut vm = VM::new(common::compile_source_hermetic(source));
    vm.set_http_allowed_hosts(vec!["127.0.0.1".into()]);
    vm.set_async_io(true);
    vm.set_max_io_bytes(4);
    let budget = vm.heap().io_budget().unwrap().clone();
    let mut runtime = hiko_vm::runtime::Runtime::new();
    let pid = runtime.spawn_root_vm(vm);
    runtime.run_to_completion().unwrap();
    let Some(hiko_vm::process::ProcessStatus::Failed(failure)) = runtime.get_status(pid) else {
        panic!("expected async I/O rejection");
    };
    let error = failure.to_string();
    assert!(
        error.contains("async I/O requires ThreadedRuntime"),
        "{error}"
    );
    assert_eq!(budget.remaining(), 4);
}

#[test]
fn abandoning_a_vm_owned_upload_releases_both_debits() {
    use hiko_vm::vm::RunResult;
    let source = r#"import Http.Client
val _ = Client.request ("POST", "http://127.0.0.1/", [], "data")"#;
    for cancel in [true, false] {
        let mut vm = VM::new(common::compile_source_hermetic(source));
        vm.set_http_allowed_hosts(vec!["127.0.0.1".into()]);
        vm.set_async_io(true);
        vm.set_max_io_bytes(4);
        assert!(vm.run().unwrap_err().is_runtime_request());
        assert_eq!(vm.heap().io_bytes_used(), 4);
        assert_eq!(vm.heap().remaining_io_bytes(), Some(0));
        let original = vm.heap().io_budget().unwrap().clone();
        if cancel {
            vm.set_max_io_bytes(4);
            vm.request_cancellation();
            assert!(matches!(vm.run_slice(1000), RunResult::Cancelled));
        } else {
            vm.set_fuel(0);
            assert!(matches!(vm.run_slice(1000), RunResult::Failed(_)));
        }
        assert!(vm.take_runtime_request().is_none());
        assert_eq!(original.remaining(), 4);
        assert_eq!(vm.heap().remaining_io_bytes(), Some(4));
        assert_eq!(vm.heap().io_bytes_used(), 0);
    }
}

#[test]
fn final_response_before_upload_can_use_the_unsent_body_budget() {
    for mode in [Mode::Sync, Mode::Threaded] {
        response(mode, "early", b"x", IGNORE, 417, b"", |vm| {
            vm.set_max_io_bytes(4)
        })
        .unwrap();
    }
}

#[test]
fn response_cap_charges_the_consumed_prefix_before_stopping() {
    for mode in [Mode::Sync, Mode::Threaded] {
        let mut budget = None;
        let err = request(mode, "get", b"oversized", IGNORE, |vm| {
            let mut limits = vm.io_limits();
            limits.max_http_response_bytes = 3;
            vm.set_io_limits(limits);
            budget = vm.heap().io_budget().cloned();
        })
        .unwrap_err();
        assert!(err.contains("max_http_response_bytes"), "{mode:?}: {err}");
        assert_eq!(budget.unwrap().used(), 4, "{mode:?}");
        let mut budget = None;
        let err = request(mode, "get", b"oversized", IGNORE, |vm| {
            vm.set_max_io_bytes(3);
            budget = vm.heap().io_budget().cloned();
        })
        .unwrap_err();
        assert!(err.contains("io limit exceeded"), "{mode:?}: {err}");
        assert_eq!(budget.unwrap().remaining(), 0, "{mode:?}");
    }
}

#[cfg(feature = "builtin-testing")]
#[test]
fn admission_precedes_method_and_header_checks() {
    for (url, method, header, expected) in [
        ("not a URI", "GET", "x", "InvalidRequest"),
        ("ftp://allowed.invalid/", "GET", "x", "InvalidRequest"),
        (
            "http://allowed.invalid:65536/",
            "GET",
            "x",
            "InvalidRequest",
        ),
        ("http://[::1]:bad/", "GET", "x", "InvalidRequest"),
        ("http://[::1]/", "GET", "bad key", "InvalidHeader"),
        ("http://[::1]/", "POST", "Content-Length", "InvalidHeader"),
        ("https://allowed.invalid/", "BAD", "x", "InvalidRequest"),
        (
            "https://allowed.invalid/",
            "GET",
            "bad key",
            "InvalidHeader",
        ),
        ("https://denied.invalid/", "BAD", "bad key", "denied"),
    ] {
        let case = if expected == "denied" {
            "_ => ()".to_owned()
        } else {
            format!("Result.Err Client.{expected} => () | _ => Testing.fail \"classification\"")
        };
        let program = common::compile_source_hermetic(&format!(
            r#"import Http.Client
            import Std.Result
            import Std.Testing
            val _ = case Client.request ("{method}", "{url}", [("{header}", "v")], "no dispatch") of {case}"#
        ));
        for mode in [Mode::Sync, Mode::Threaded] {
            let mut vm = VM::new(program.clone());
            vm.set_http_allowed_hosts(vec!["allowed.invalid".into(), "[::1]".into()]);
            let error = match mode {
                Mode::Sync => vm.run().err().map(|e| e.message),
                Mode::Threaded => {
                    let runtime = ThreadedRuntime::new(1);
                    let pid = runtime.spawn_root_vm(vm);
                    runtime.run_to_completion().unwrap();
                    runtime.failure(pid).map(|e| e.to_string())
                }
            };
            if expected == "denied" {
                assert!(error.unwrap().contains("not in allowed hosts"));
            } else {
                assert_eq!(error, None);
            }
        }
    }
}

#[cfg(feature = "builtin-testing")]
#[test]
fn bad_response_length_is_a_protocol_failure_not_a_request_error() {
    let check = r#"import Std.Testing
        fun check r = case r of Result.Err (Client.Transport Client.Protocol) => () | _ => Testing.fail "wrong origin""#;
    for mode in [Mode::Sync, Mode::Threaded] {
        response(
            mode,
            "get",
            b"",
            check,
            200,
            b"Content-Length: nope\r\n",
            |_| {},
        )
        .unwrap();
    }
}

#[cfg(feature = "builtin-testing")]
#[test]
fn malformed_bodies_keep_the_decoder_error() {
    for (format, body, pattern, condition) in [
        (
            "json",
            &b"{"[..],
            "Client.JsonDecode {line=l,column=c}",
            "l = 1 andalso c = 1",
        ),
        ("msgpack", b"\xc1", "Client.MessagePackDecode", "true"),
        ("json", b"x\xff", "Client.InvalidUtf8 n", "n = 1"),
        ("get", b"x\xff", "Client.InvalidUtf8 n", "n = 1"),
        ("text", b"x\xff", "Client.InvalidUtf8 n", "n = 1"),
    ] {
        let check = format!(
            "import Std.Testing\nfun check r = case r of Result.Err ({pattern}) => if {condition} then () else Testing.fail \"wrong position\" | _ => Testing.fail \"wrong error\""
        );
        for mode in [Mode::Sync, Mode::Threaded] {
            request(mode, format, body, &check, |_| {}).unwrap();
            let error = request(mode, format, body, &check, |vm| {
                vm.set_max_io_bytes(body.len() as u64 - 1)
            })
            .unwrap_err();
            assert!(
                error.contains("max_io_bytes") || error.contains("io limit exceeded"),
                "{error}"
            );
        }
    }
}

#[cfg(feature = "builtin-testing")]
#[test]
fn status_and_raw_header_matrix() {
    let headers=b"X-Test: first\r\nx-TEST: second\r\nX-Empty: \r\nX-Raw: good\r\nX-Raw: a\xff\r\nLocation: https://ungranted.invalid/\r\n";
    for status in [200, 302, 404, 500] {
        let check = format!(
            r#"import Std.Testing
            fun check response = case response of
                Result.Err _ => Testing.fail "response"
              | Result.Ok ({status}, h, _) =>
                let
                  val _ = case Client.header_text "x-test" h of Result.Ok ["first", "second"] => () | _ => Testing.fail "order"
                  val _ = case Client.header_text "x-empty" h of Result.Ok [""] => () | _ => Testing.fail "empty"
                  val _ = case Client.header_text "missing" h of Result.Ok [] => () | _ => Testing.fail "absent"
                  val _ = case Client.header_bytes "X-RAW" h of [_, _] => () | _ => Testing.fail "raw"
                in case Client.header_text "x-raw" h of Result.Err (Client.HeaderInvalidUtf8 {{value_index=i,byte_offset=b}}) => if i = 1 andalso b = 1 then () else Testing.fail "wrong position" | _ => Testing.fail "offset" end
              | _ => Testing.fail "status""#
        );
        for mode in [Mode::Sync, Mode::Threaded] {
            for (format, body) in [
                ("get", &b"ok"[..]),
                ("text", b"ok"),
                ("bytes", b"x\xff"),
                ("json", b"true"),
                ("msgpack", b"\xc3"),
            ] {
                response(mode, format, body, &check, status, headers, |_| {})
                    .unwrap_or_else(|e| panic!("{mode:?} {format} {status}: {e}"));
            }
        }
    }
}

#[test]
fn delivery_work_tracks_payload_not_tags() {
    // Status and the two response headers account for 40 bytes here.
    for (n, bytes, work) in [(984, 1024, 11), (985, 1025, 12)] {
        let text = "x".repeat(n);
        let body = format!("\"{text}\"");
        let string = S::String(text.into());
        let tagged = S::Data {
            tag: 4,
            fields: vec![string.clone()],
        };
        for value in [string, tagged] {
            let response = S::Tuple(vec![
                S::Int(200),
                S::List(vec![
                    S::Tuple(vec![
                        S::String("content-length".into()),
                        S::Bytes(body.len().to_string().into_bytes().into()),
                    ]),
                    S::Tuple(vec![
                        S::String("connection".into()),
                        S::Bytes(b"close"[..].into()),
                    ]),
                ]),
                value,
            ]);
            assert_eq!(response.estimated_bytes(), bytes);
            assert_eq!(
                SENDABLE_BOUNDARY_BASE_HOST_WORK + host_work_for_sendable(&response),
                work
            );
        }
        let run = |limit| {
            request(Mode::Threaded, "json", body.as_bytes(), IGNORE, |vm| {
                vm.set_max_host_work(limit)
            })
        };
        run(work).unwrap();
        let err = run(work - 1).unwrap_err();
        assert!(err.contains("host work budget exceeded"), "{err}");
    }
}

#[test]
fn tagged_array_requires_heap_for_elements_and_list_cells() {
    let body = format!("[{}]", vec!["null"; 256].join(","));
    for mode in [Mode::Sync, Mode::Threaded] {
        let run = |limit| {
            request(mode, "json", body.as_bytes(), IGNORE, |vm| {
                vm.set_max_heap(limit)
            })
        };
        run(1024).unwrap();
        let err = run(400).unwrap_err();
        assert!(err.contains("heap limit exceeded"), "{mode:?}: {err}");
    }
}
