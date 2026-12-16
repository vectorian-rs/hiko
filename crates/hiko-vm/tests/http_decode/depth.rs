use super::*;
#[path = "../common/subprocess.rs"]
mod subprocess;
use subprocess::{isolated, isolated_cases};

#[derive(Clone, Copy)]
enum Shape {
    Array,
    Map,
    Mixed,
}

// Even HTTP-only builds must check Ok. Division by zero fails a bad match
// without importing Std.Testing (not present in that feature set).
fn check_body(depth: usize, shape: Shape, http: bool) -> String {
    if depth > 127 {
        return if http {
            IGNORE.into()
        } else {
            format!("import Std.Json\n{IGNORE}")
        };
    }
    if !cfg!(feature = "builtin-json") {
        return "fun check r = case r of Result.Ok _ => 1 | _ => 1 / 0".into();
    }
    let object = match shape {
        Shape::Array => "false",
        Shape::Map => "true",
        Shape::Mixed => "n mod 2 = 1",
    };
    let pattern = if http { "(200, _, v)" } else { "v" };
    format!(
        r#"import Std.Json
        fun walk n v = case v of
            Json.JInt 7 => if n = 0 then 1 else 1 / 0
          | Json.JArray [x] => if {object} then 1 / 0 else walk (n - 1) x
          | Json.JObject [("x", x)] => if {object} then walk (n - 1) x else 1 / 0
          | _ => 1 / 0
        fun check r = case r of Result.Ok {pattern} => walk {depth} v | _ => 1 / 0"#
    )
}

fn nested(depth: usize, shape: Shape) -> (String, Vec<u8>) {
    let mut json = String::new();
    let mut close = String::new();
    let mut packed = Vec::new();
    for n in (1..=depth).rev() {
        let object = match shape {
            Shape::Array => false,
            Shape::Map => true,
            Shape::Mixed => n % 2 == 1,
        };
        if object {
            json.push_str(r#"{"x":"#);
            close.push('}');
            packed.extend([0x81, 0xa1, b'x']);
        } else {
            json.push('[');
            close.push(']');
            packed.push(0x91);
        }
    }
    json.push('7');
    json.extend(close.chars().rev());
    packed.push(7);
    (json, packed)
}

fn http(mode: Mode, format: &str, body: &[u8], check: &str, refused: bool) {
    assert!(body.len() <= 1024 * 1024);
    if !refused {
        request(mode, format, body, check, |_| {}).unwrap();
        return;
    }
    let mut budget = None;
    let error = request(mode, format, body, check, |vm| {
        budget = vm.heap().io_budget().cloned()
    })
    .unwrap_err();
    let expected = if format == "json" {
        "JSON nesting limit exceeded"
    } else {
        "http_msgpack: depth limit exceeded"
    };
    assert!(error.contains(expected), "{mode:?} {format}: {error}");
    assert_eq!(budget.unwrap().used(), body.len() as u64);
    let limited = request(mode, format, body, IGNORE, |vm| {
        vm.set_max_io_bytes(body.len() as u64 - 1)
    })
    .unwrap_err();
    assert!(
        limited.contains("max_io_bytes") || limited.contains("io limit exceeded"),
        "{limited}"
    );
}

#[test]
fn depth_cleanup_and_error_order() {
    isolated(|| {
        let (json, packed) = nested(126, Shape::Mixed);
        let (_, mut too_deep) = nested(128, Shape::Map);
        *too_deep.last_mut().unwrap() = 0xc1;
        let key = [0xa1, b'x'];
        let replaced = [&[0x82][..], &key, &packed, &key, &[7]].concat();
        let duplicate = format!(r#"{{"x":{json},"x":7}}"#);
        let truncated = [&[0x92][..], &packed].concat();
        let invalid = [&truncated[..], &[0xc1]].concat();
        let syntax_first = [&[0x92, 0xc1][..], &too_deep].concat();
        let bad_json = "fun check r = case r of Result.Err (Client.JsonDecode _) => 1 | _ => 1 / 0";
        let bad_pack =
            "fun check r = case r of Result.Err Client.MessagePackDecode => 1 | _ => 1 / 0";
        for mode in [Mode::Sync, Mode::Threaded] {
            http(mode, "msgpack", &too_deep, IGNORE, true);
            let check = check_body(1, Shape::Map, true);
            request(mode, "json", duplicate.as_bytes(), &check, |_| {}).unwrap();
            request(mode, "msgpack", &replaced, &check, |_| {}).unwrap();
            for text in [
                format!("[{json},"),
                format!("[{json},?]"),
                format!("[?,[[{json}]]]"),
            ] {
                request(mode, "json", text.as_bytes(), bad_json, |_| {}).unwrap();
            }
            for bytes in [&truncated, &invalid, &syntax_first] {
                request(mode, "msgpack", bytes, bad_pack, |_| {}).unwrap();
            }
            // array32, map32 and str32 with no data after the count.
            for marker in [0xdd, 0xdf, 0xdb] {
                request(
                    mode,
                    "msgpack",
                    &[marker, 255, 255, 255, 255],
                    bad_pack,
                    |_| {},
                )
                .unwrap();
            }
        }
    });
}

#[cfg(feature = "builtin-json")]
#[test]
fn depth_recoverable_failures_do_not_poison_the_vm() {
    isolated(|| {
        let (nested, _) = nested(126, Shape::Map);
        let partial = format!("[{nested},");
        let source = format!(
            r#"import Std.Result
            import Std.Json
            fun retry n = if n = 0 then
                (case Json.parse "7" of Result.Ok (Json.JInt 7) => 1 | _ => 1 / 0)
              else case Json.parse {partial:?} of
                Result.Err (Json.InvalidSyntax _) => retry (n - 1)
              | _ => 1 / 0
            val _ = retry 8"#
        );
        for mode in [Mode::Sync, Mode::Threaded] {
            run(mode, VM::new(common::compile_source_hermetic(&source))).unwrap();
        }
    });
}

fn depth_limits(shape: Shape) {
    // Depth zero is a shallow success in a fresh child after the terminal stops.
    isolated_cases(&[126, 127, 128, 4096, 0], |depth| {
        let (json, packed) = nested(depth, shape);
        let check = check_body(depth, shape, true);
        for mode in [Mode::Sync, Mode::Threaded] {
            http(mode, "json", json.as_bytes(), &check, depth > 127);
            http(mode, "msgpack", &packed, &check, depth > 127);
            #[cfg(feature = "builtin-json")]
            {
                let check = check_body(depth, shape, false);
                let source =
                    format!("import Std.Result\n{check}\nval _ = check (Json.parse {json:?})");
                let result = run(mode, VM::new(common::compile_source_hermetic(&source)));
                if depth > 127 {
                    let error = result.unwrap_err();
                    assert!(error.contains("JSON nesting limit exceeded"), "{error}");
                } else {
                    result.unwrap();
                }
            }
        }
    });
}

#[test]
fn depth_limits_arrays() {
    depth_limits(Shape::Array);
}

#[test]
fn depth_limits_maps() {
    depth_limits(Shape::Map);
}

#[test]
fn depth_limits_mixed() {
    depth_limits(Shape::Mixed);
}
