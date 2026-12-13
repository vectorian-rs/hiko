#![cfg(feature = "builtin-http")]

mod common;

use hiko_compile::compiler::Compiler;
use hiko_syntax::{lexer::Lexer, parser::Parser};
use hiko_vm::sendable::{
    SENDABLE_BOUNDARY_BASE_HOST_WORK, SendableValue as S, host_work_for_sendable,
};
use hiko_vm::threaded::ThreadedRuntime;
use hiko_vm::vm::VM;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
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
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let source = format!(
        "import Http.Client\n{check}\n\
         val response = Client.request_{format} (\"GET\", \"http://{addr}/\", [], \"\")\n\
         val _ = check response"
    );
    let parsed = Parser::new(Lexer::new(&source, 0).tokenize().unwrap())
        .parse_program()
        .unwrap();
    let (program, _) = Compiler::compile_file_with_options(
        parsed,
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("http_decode.hml"),
        common::hermetic_loader_options(),
    )
    .unwrap();
    let mut vm = VM::new(program);
    vm.set_http_allowed_hosts(vec!["127.0.0.1".into()]);
    vm.set_max_io_bytes(body.len() as u64);
    configure(&mut vm);

    thread::scope(|scope| {
        let server = scope.spawn(move || serve(listener, body));
        let result = match mode {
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
        };
        // Report the VM's error before any server error it caused.
        result.and(
            server
                .join()
                .unwrap()
                .map_err(|e| format!("loopback server: {e}")),
        )
    })
}

fn serve(listener: TcpListener, body: &[u8]) -> std::io::Result<()> {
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
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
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
                   fun check response = Testing.equal response
                     (200, [("content-length", "{}"), ("connection", "close")], {expected}) "response""#,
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
fn malformed_bodies_keep_the_decoder_error() {
    for (format, body) in [("json", b"{"), ("msgpack", b"\xc1")] {
        let run =
            |mode| request(mode, format, body, IGNORE, |vm| vm.set_max_io_bytes(1024)).unwrap_err();
        let error = run(Mode::Sync);
        assert!(error.starts_with(&format!("http_{format}:")), "{error}");
        assert_eq!(run(Mode::Threaded), error);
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
                        S::String(body.len().to_string().into()),
                    ]),
                    S::Tuple(vec![
                        S::String("connection".into()),
                        S::String("close".into()),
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
