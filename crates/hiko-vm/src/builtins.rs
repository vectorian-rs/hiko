use crate::heap::Heap;
use crate::value::{BuiltinFn, HeapObject, Value};

#[cfg(any(feature = "builtin-json", feature = "builtin-json-reader"))]
pub(crate) mod json_work;
pub(crate) mod support;

#[cfg(any(feature = "builtin-json", feature = "builtin-http"))]
mod json_value;

#[cfg(any(
    feature = "builtin-filesystem",
    feature = "builtin-http",
    feature = "builtin-json",
    feature = "builtin-string"
))]
pub(crate) use support::alloc_list;

#[cfg(any(
    feature = "builtin-string",
    feature = "builtin-bytes",
    feature = "builtin-json"
))]
fn natural_length(length: usize) -> Result<Value, String> {
    i64::try_from(length)
        .map(Value::Int)
        .map_err(|_| "length exceeds Natural range".into())
}

pub(crate) fn heap_alloc(heap: &mut Heap, obj: HeapObject) -> Result<Value, String> {
    heap.alloc(obj).map(Value::Heap).map_err(|e| e.to_string())
}
#[cfg(any(feature = "builtin-json", all(test, feature = "builtin-string")))]
pub(crate) use support::collect_list;
#[cfg(any(feature = "builtin-regex", feature = "builtin-string"))]
pub(crate) use support::string_pair;
#[cfg(any(
    feature = "builtin-bytes",
    feature = "builtin-hash",
    feature = "builtin-http",
    feature = "builtin-json",
    feature = "builtin-random",
    feature = "builtin-regex",
    feature = "builtin-string"
))]
pub(crate) use support::{charge, host_work};
pub(crate) use support::{extract_pid_list_arg, extract_string_arg};

#[cfg(feature = "builtin-json")]
pub(crate) use json_value::json_to_hiko;
#[cfg(feature = "builtin-http")]
pub(crate) use json_value::json_value_to_sendable;

#[cfg(feature = "builtin-json")]
pub(crate) use json_value::hiko_to_json_string;

#[cfg(feature = "builtin-http")]
pub(crate) use http::prepare;

#[cfg(any(feature = "builtin-http", feature = "builtin-bytes"))]
pub(crate) fn strict_utf8(bytes: &[u8]) -> Result<&str, i64> {
    std::str::from_utf8(bytes).map_err(|e| e.valid_up_to() as i64)
}

#[cfg(feature = "builtin-bytes")]
mod bytes;
#[cfg(feature = "builtin-convert")]
mod convert;
#[cfg(feature = "builtin-date")]
pub(crate) mod date;
#[cfg(feature = "builtin-dict")]
mod dict;
#[cfg(feature = "builtin-env")]
mod env;
#[cfg(feature = "builtin-exec")]
mod exec;
#[cfg(feature = "builtin-filesystem")]
mod filesystem;
#[cfg(feature = "builtin-hash")]
mod hash;
#[cfg(feature = "builtin-http")]
mod http;
#[cfg(feature = "builtin-json")]
mod json;
#[cfg(feature = "builtin-math")]
mod math;
#[cfg(feature = "builtin-convert")]
mod numeric;
#[cfg(feature = "builtin-path")]
mod path;
#[cfg(feature = "builtin-process")]
mod process;
#[cfg(feature = "builtin-random")]
mod random;
#[cfg(feature = "builtin-regex")]
mod regex;
#[cfg(feature = "builtin-stdio")]
pub(crate) mod stdio;
#[cfg(feature = "builtin-string")]
mod string;
#[cfg(feature = "builtin-system")]
mod system;
#[cfg(feature = "builtin-testing")]
mod testing;
#[cfg(feature = "builtin-time")]
pub(crate) mod time;

mod integer_domain;

pub(crate) fn builtin_entries() -> Vec<(&'static str, BuiltinFn)> {
    let mut entries = Vec::new();
    append_builtin_entries(&mut entries);
    entries
}

fn append_builtin_entries(_entries: &mut Vec<(&'static str, BuiltinFn)>) {
    #[cfg(feature = "builtin-stdio")]
    _entries.extend(stdio::entries());

    #[cfg(feature = "builtin-convert")]
    {
        _entries.extend(convert::entries());
        _entries.extend(numeric::entries());
    }

    #[cfg(feature = "builtin-string")]
    _entries.extend(string::entries());

    #[cfg(feature = "builtin-regex")]
    _entries.extend(regex::entries());

    #[cfg(feature = "builtin-json")]
    _entries.extend(json::entries());

    #[cfg(feature = "builtin-math")]
    _entries.extend(math::entries());

    #[cfg(feature = "builtin-bytes")]
    _entries.extend(bytes::entries());

    #[cfg(feature = "builtin-hash")]
    _entries.extend(hash::entries());

    #[cfg(feature = "builtin-random")]
    _entries.extend(random::entries());

    #[cfg(feature = "builtin-env")]
    _entries.extend(env::entries());

    #[cfg(feature = "builtin-time")]
    _entries.extend(time::entries());

    #[cfg(feature = "builtin-date")]
    _entries.extend(date::entries());

    #[cfg(feature = "builtin-process")]
    _entries.extend(process::entries());

    #[cfg(feature = "builtin-path")]
    _entries.extend(path::entries());

    #[cfg(feature = "builtin-filesystem")]
    _entries.extend(filesystem::entries());

    #[cfg(feature = "builtin-http")]
    _entries.extend(http::entries());

    #[cfg(feature = "builtin-exec")]
    _entries.extend(exec::entries());

    #[cfg(feature = "builtin-system")]
    _entries.extend(system::entries());

    #[cfg(feature = "builtin-testing")]
    _entries.extend(testing::entries());

    #[cfg(feature = "builtin-json-reader")]
    _entries.extend(crate::vm::json_reader::entries());

    #[cfg(feature = "builtin-dict")]
    _entries.extend(dict::entries());

    _entries.extend_from_slice(integer_domain::ENTRIES);
}

#[cfg(test)]
// Used by the tests of whichever builtin domains are enabled; with every
// domain on, a helper no test uses is still reported.
#[cfg_attr(not(feature = "builtin-all"), allow(dead_code))]
pub(super) mod test_helpers {
    use super::*;
    use smallvec::smallvec;

    pub fn heap_string(value: Value, heap: &Heap) -> String {
        match value {
            Value::Heap(r) => match heap.get(r).unwrap() {
                HeapObject::String(text) => text.to_string(),
                other => panic!("expected string, got {other:?}"),
            },
            other => panic!("expected heap string, got {other:?}"),
        }
    }

    pub fn data_fields(value: Value, heap: &Heap, expected: u16) -> &[Value] {
        let Value::Heap(r) = value else {
            panic!("expected data, got {value:?}")
        };
        let HeapObject::Data { tag, fields } = heap.get(r).unwrap() else {
            panic!("not data")
        };
        assert_eq!(*tag, expected);
        fields
    }

    pub fn success(value: Value, heap: &Heap) -> Value {
        let [value] = data_fields(value, heap, hiko_builtin_meta::RESULT_OK_TAG) else {
            panic!("expected one Ok field")
        };
        *value
    }

    pub fn failure(value: Value, heap: &Heap, tag: u16) -> &[Value] {
        let [error] = data_fields(value, heap, hiko_builtin_meta::RESULT_ERR_TAG) else {
            panic!("expected one Err field")
        };
        data_fields(*error, heap, tag)
    }

    pub fn string_arg(heap: &mut Heap, text: &str) -> Value {
        heap_alloc(heap, HeapObject::String(text.into())).unwrap()
    }

    pub fn tuple2(heap: &mut Heap, left: Value, right: Value) -> Value {
        heap_alloc(heap, HeapObject::Tuple(smallvec![left, right])).unwrap()
    }

    pub fn tuple3(heap: &mut Heap, a: Value, b: Value, c: Value) -> Value {
        heap_alloc(heap, HeapObject::Tuple(smallvec![a, b, c])).unwrap()
    }

    pub fn assert_int(value: Value, expected: i64) {
        match value {
            Value::Int(n) => assert_eq!(n, expected),
            other => panic!("expected Int({expected}), got {other:?}"),
        }
    }

    pub fn assert_bool(value: Value, expected: bool) {
        match value {
            Value::Bool(b) => assert_eq!(b, expected),
            other => panic!("expected Bool({expected}), got {other:?}"),
        }
    }

    pub fn assert_char(value: Value, expected: char) {
        match value {
            Value::Char(c) => assert_eq!(c, expected),
            other => panic!("expected Char({expected}), got {other:?}"),
        }
    }

    pub fn assert_float_approx(value: Value, expected: f64, epsilon: f64) {
        match value {
            Value::Float(f) => {
                assert!(
                    (f - expected).abs() < epsilon,
                    "expected ~{expected}, got {f}"
                );
            }
            other => panic!("expected Float(~{expected}), got {other:?}"),
        }
    }

    pub fn collect_string_list(value: Value, heap: &Heap) -> Vec<String> {
        let elems = support::collect_list(heap, value).unwrap();
        elems.iter().map(|v| heap_string(*v, heap)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn builtin_names_are_unique() {
        let entries = builtin_entries();
        let mut seen = HashSet::new();
        let mut duplicates = Vec::new();
        for (name, _) in &entries {
            if !seen.insert(name) {
                duplicates.push(*name);
            }
        }
        assert!(
            duplicates.is_empty(),
            "duplicate builtin names: {:?}",
            duplicates
        );
        assert_eq!(seen.len(), entries.len());
    }

    /// The type checker binds every name in `hiko_builtin_meta::builtins()`,
    /// so the VM must register exactly the same set under the same features.
    #[test]
    fn registered_builtins_match_builtin_metadata() {
        use std::collections::BTreeSet;
        let registered: BTreeSet<&str> = builtin_entries().into_iter().map(|(n, _)| n).collect();
        let declared: BTreeSet<&str> = hiko_builtin_meta::builtins().map(|m| m.name).collect();
        let missing_metadata: Vec<_> = registered.difference(&declared).collect();
        let missing_registration: Vec<_> = declared.difference(&registered).collect();
        assert!(
            missing_metadata.is_empty() && missing_registration.is_empty(),
            "registered but not declared: {missing_metadata:?}; declared but not registered: {missing_registration:?}"
        );
    }
}

/// Host work must grow with the input a builtin walks, so a large input
/// cannot cost the same as a small one.
#[cfg(all(
    test,
    feature = "builtin-string",
    feature = "builtin-bytes",
    feature = "builtin-regex",
    feature = "builtin-json",
    feature = "builtin-hash",
    feature = "builtin-random"
))]
mod host_work_tests {
    use super::test_helpers::*;
    use super::*;

    fn call(name: &str, heap: &mut Heap, arg: Value) -> Value {
        let (_, builtin) = builtin_entries()
            .into_iter()
            .find(|(n, _)| *n == name)
            .unwrap_or_else(|| panic!("no builtin {name}"));
        builtin(&[arg], heap).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    /// The host work one call of `name` charges, for an input built from
    /// `n` bytes by `build`.
    fn charged(name: &str, n: usize, build: impl Fn(&mut Heap, usize) -> Value) -> u64 {
        let mut heap = Heap::new();
        let arg = build(&mut heap, n);
        let before = heap.host_work_used();
        call(name, &mut heap, arg);
        heap.host_work_used() - before
    }

    fn text(heap: &mut Heap, n: usize) -> Value {
        string_arg(heap, &"a".repeat(n))
    }

    fn bytes(heap: &mut Heap, n: usize) -> Value {
        heap_alloc(heap, HeapObject::Bytes(vec![b'a'; n].into())).unwrap()
    }

    fn json_array(heap: &mut Heap, n: usize) -> Value {
        let items = vec!["1"; n / 2].join(",");
        string_arg(heap, &format!("[{items}]"))
    }

    fn parsed_array(h: &mut Heap, n: usize) -> Value {
        let a = json_array(h, n);
        success(call("json_parse", h, a), h)
    }

    fn with_strings(heap: &mut Heap, first: Value, rest: &[&str]) -> Value {
        let mut fields = vec![first];
        fields.extend(rest.iter().map(|s| string_arg(heap, s)));
        heap_alloc(heap, HeapObject::Tuple(fields.into())).unwrap()
    }

    #[cfg(feature = "builtin-http")]
    #[test]
    fn outcome_growth_parsed_queries_and_header_scans() {
        for name in [
            "http_header_bytes",
            "http_header_text",
            "json_length",
            "json_get",
        ] {
            let mut last = None;
            for n in [64, 128, 256] {
                let mut h = Heap::new();
                let arg = match name {
                    "json_length" => parsed_array(&mut h, 2 * n),
                    "json_get" => {
                        let a = parsed_array(&mut h, 2 * n);
                        let index = heap_alloc(
                            &mut h,
                            HeapObject::Data {
                                tag: 1,
                                fields: smallvec::smallvec![Value::Int(n as i64 - 1)],
                            },
                        )
                        .unwrap();
                        let path = alloc_list(&mut h, vec![index]).unwrap();
                        tuple2(&mut h, a, path)
                    }
                    _ => {
                        let key = string_arg(&mut h, "X-Name");
                        let value = bytes(&mut h, 16);
                        let pair = tuple2(&mut h, key, value);
                        let headers = alloc_list(&mut h, vec![pair; n]).unwrap();
                        tuple2(&mut h, key, headers)
                    }
                };
                let before = (h.host_work_used(), h.successful_allocations());
                let result = call(name, &mut h, arg);
                if name != "http_header_bytes" {
                    success(result, &h);
                }
                let work = h.host_work_used() - before.0;
                let objects = h.successful_allocations() - before.1;
                eprintln!("{name} n={n} host_work={work} gc_objects={objects}");
                if let Some((w, a)) = last {
                    assert!(work > w && work <= 2 * w && objects <= 2 * a);
                }
                last = Some((work, objects));
                h.set_max_host_work(h.host_work_used() + work - 1);
                let (_, builtin) = builtin_entries()
                    .into_iter()
                    .find(|(k, _)| *k == name)
                    .unwrap();
                assert!(builtin(&[arg], &mut h).unwrap_err().contains("host work"));
            }
        }
    }

    #[test]
    fn charges_grow_with_input_size() {
        type Build = fn(&mut Heap, usize) -> Value;
        let cases: &[(&str, Build)] = &[
            ("string_length", text),
            ("substring", |h, n| {
                let s = text(h, n);
                tuple3(h, s, Value::Int(n as i64 - 8), Value::Int(8))
            }),
            ("string_contains", |h, n| {
                let s = text(h, n);
                with_strings(h, s, &["zz"])
            }),
            ("trim", text),
            ("to_upper", text),
            ("to_lower", text),
            ("to_upper", |h, n| string_arg(h, &"ß".repeat(n / 2))),
            ("starts_with", |h, n| {
                let s = text(h, n);
                let prefix = text(h, n);
                tuple2(h, s, prefix)
            }),
            ("split", |h, n| {
                let s = text(h, n);
                with_strings(h, s, &[","])
            }),
            ("string_replace", |h, n| {
                let s = text(h, n);
                with_strings(h, s, &["a", "b"])
            }),
            ("string_join", |h, n| {
                let parts = (0..n / 16)
                    .map(|_| string_arg(h, "abcdefghijklmnop"))
                    .collect();
                let list = alloc_list(h, parts).unwrap();
                with_strings(h, list, &[""])
            }),
            ("string_to_bytes", text),
            ("bytes_to_string", bytes),
            ("bytes_slice", |h, n| {
                let b = bytes(h, n);
                tuple3(h, b, Value::Int(0), Value::Int(n as i64))
            }),
            ("blake3", bytes),
            ("regex_match", |h, n| {
                let s = text(h, n);
                with_strings(h, s, &["z+"])
            }),
            ("regex_replace", |h, n| {
                let s = text(h, n);
                with_strings(h, s, &["a", "b"])
            }),
            ("json_parse", json_array),
            ("json_length", parsed_array),
            ("json_get", |h, n| {
                let a = parsed_array(h, n);
                let index = heap_alloc(
                    h,
                    HeapObject::Data {
                        tag: 1,
                        fields: smallvec::smallvec![Value::Int(n as i64)],
                    },
                )
                .unwrap();
                let path = alloc_list(h, vec![index]).unwrap();
                tuple2(h, a, path)
            }),
            ("json_to_string", parsed_array),
            ("random_bytes", |_, n| Value::Int(n as i64)),
            ("rng_seed", bytes),
        ];
        for (name, build) in cases {
            let small = charged(name, 16, build);
            let large = charged(name, 64 * 1024, build);
            // Every per-KiB rate is at least 1, so 64 KiB adds at least 64.
            assert!(
                large >= small + 64,
                "{name}: charged {small} for 16 B and {large} for 64 KiB"
            );
        }
    }
}
