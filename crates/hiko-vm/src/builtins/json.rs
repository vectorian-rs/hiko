use super::json_value::{TAG_JARRAY, TAG_JOBJECT, TAG_JSTR, WriteError, reserve_value};
use super::json_work::{JSON_PARSE_HOST_WORK, JSON_PARSE_PER_KIB_HOST_WORK};
use super::*;
use crate::outcome;
use hiko_builtin_meta::JsonError;
const JSON_SERIALIZE_HOST_WORK: u64 = 55;
const JSON_SERIALIZE_PER_KIB_HOST_WORK: u64 = 2_410;
const JSON_ACCESS_HOST_WORK: u64 = 45;
const JSON_ACCESS_PER_KIB_HOST_WORK: u64 = 780;

pub(crate) fn entries() -> &'static [(&'static str, BuiltinFn)] {
    &[
        ("json_parse", json_parse as BuiltinFn),
        ("json_to_string", json_to_string),
        ("json_get", json_get),
        ("json_keys", json_keys),
        ("json_length", json_length),
    ]
}

pub(super) fn json_parse(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let json_str = match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::String(s) => s.clone(),
            _ => return Err("json_parse: expected String".into()),
        },
        _ => return Err("json_parse: expected String".into()),
    };
    charge(
        heap,
        "json_parse",
        host_work(
            JSON_PARSE_HOST_WORK,
            JSON_PARSE_PER_KIB_HOST_WORK,
            json_str.len(),
        ),
    )?;
    let result = match hiko_std_native::json::decode(&json_str)? {
        Ok(parsed) => Ok(json_to_hiko(&parsed, heap)?),
        Err(position) => Err(JsonError::InvalidSyntax(position)),
    };
    outcome::alloc(heap, result)
}

pub(super) fn json_to_string(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    // The fixed part first, so a spent budget fails before serializing; the
    // size of the text is known only afterwards.
    charge(heap, "json_to_string", JSON_SERIALIZE_HOST_WORK)?;
    let mut written = 0;
    let result = hiko_to_json_string(args[0], heap, &mut written);
    charge(
        heap,
        "json_to_string",
        host_work(0, JSON_SERIALIZE_PER_KIB_HOST_WORK, written),
    )?;
    let result = match result {
        Ok(output) => output,
        Err(WriteError::Terminal(message)) => return Err(message),
        Err(WriteError::NonFinite) => return outcome::alloc(heap, Err(JsonError::NonFinite)),
    };
    let text = heap_alloc(heap, HeapObject::String(result.into()))?;
    outcome::alloc(heap, Ok::<_, JsonError>(text))
}

fn object(heap: &Heap, value: Value) -> Result<&HeapObject, String> {
    let Value::Heap(r) = value else {
        return Err("expected JSON heap value".into());
    };
    heap.get(r).map_err(|e| e.to_string())
}

fn data(heap: &Heap, value: Value) -> Result<(u16, &[Value]), String> {
    match object(heap, value)? {
        HeapObject::Data { tag, fields } => Ok((*tag, fields)),
        _ => Err("malformed JSON data".into()),
    }
}

fn pair(heap: &Heap, value: Value) -> Result<(Value, Value), String> {
    match object(heap, value)? {
        HeapObject::Tuple(fields) if fields.len() == 2 => Ok((fields[0], fields[1])),
        _ => Err("malformed JSON pair".into()),
    }
}

fn text(heap: &Heap, value: Value) -> Result<&str, String> {
    match object(heap, value)? {
        HeapObject::String(s) => Ok(s),
        _ => Err("malformed JSON string".into()),
    }
}

// Iterate in place. In particular an early array hit need not materialize
// or even visit the remaining cells. Charge before each step.
fn next(heap: &mut Heap, name: &str, list: &mut Value) -> Result<Option<Value>, String> {
    charge(heap, name, 1)?;
    match data(heap, *list)? {
        (crate::vm::TAG_NIL, []) => Ok(None),
        (crate::vm::TAG_CONS, [head, tail]) => {
            *list = *tail;
            Ok(Some(*head))
        }
        _ => Err(format!("{name}: malformed list")),
    }
}

fn lookup(
    heap: &mut Heap,
    mut value: Value,
    mut path: Value,
) -> Result<Result<Option<Value>, JsonError>, String> {
    while let Some(step) = next(heap, "json_get", &mut path)? {
        let mut found = None;
        match data(heap, step)? {
            (0, [key]) => {
                let key = *key;
                let (TAG_JOBJECT, [pairs]) = data(heap, value)? else {
                    return Ok(Err(JsonError::WrongKind));
                };
                let mut pairs = *pairs;
                while let Some(entry) = next(heap, "json_get", &mut pairs)? {
                    let (name, item) = pair(heap, entry)?;
                    let len = text(heap, name)?.len();
                    if len == text(heap, key)?.len() {
                        charge(
                            heap,
                            "json_get",
                            host_work(0, JSON_ACCESS_PER_KIB_HOST_WORK, len),
                        )?;
                        // Last match wins for hand-built duplicate fields.
                        if text(heap, name)? == text(heap, key)? {
                            found = Some(item);
                        }
                    }
                }
            }
            (1, [Value::Int(n)]) => {
                let mut n = *n;
                if n < 0 {
                    return Err("json_get: invalid Natural index".into());
                }
                let (TAG_JARRAY, [items]) = data(heap, value)? else {
                    return Ok(Err(JsonError::WrongKind));
                };
                let mut items = *items;
                while let Some(item) = next(heap, "json_get", &mut items)? {
                    if n == 0 {
                        found = Some(item);
                        break;
                    }
                    n -= 1;
                }
            }
            _ => return Err("json_get: malformed path".into()),
        }
        let Some(item) = found else {
            return Ok(Ok(None));
        };
        value = item;
    }
    Ok(Ok(Some(value)))
}

pub(super) fn json_get(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    charge(heap, "json_get", JSON_ACCESS_HOST_WORK)?;
    let (value, path) = pair(heap, args[0])?;
    let result = match lookup(heap, value, path)? {
        Ok(value) => Ok(outcome::option(heap, value)?),
        Err(error) => Err(error),
    };
    outcome::alloc(heap, result)
}

pub(super) fn json_keys(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    charge(heap, "json_keys", JSON_ACCESS_HOST_WORK)?;
    let (TAG_JOBJECT, [pairs]) = data(heap, args[0])? else {
        return outcome::alloc(heap, Err(JsonError::WrongKind));
    };
    let mut pairs = *pairs;
    let mut keys = Vec::new();
    while let Some(entry) = next(heap, "json_keys", &mut pairs)? {
        let (key, _) = pair(heap, entry)?;
        reserve_value(heap, "json_keys", &mut keys)?;
        keys.push(key);
    }
    let list = alloc_list(heap, keys)?;
    outcome::alloc(heap, Ok::<_, JsonError>(list))
}

pub(super) fn json_length(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    charge(heap, "json_length", JSON_ACCESS_HOST_WORK)?;
    let len = match data(heap, args[0])? {
        (TAG_JSTR, [s]) => text(heap, *s)?.len(),
        (TAG_JARRAY | TAG_JOBJECT, [items]) => {
            let mut items = *items;
            let mut len = 0;
            while next(heap, "json_length", &mut items)?.is_some() {
                len += 1;
            }
            len
        }
        _ => return outcome::alloc(heap, Err(JsonError::WrongKind)),
    };
    outcome::alloc(heap, Ok::<_, JsonError>(super::natural_length(len)?))
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::*;
    use super::*;

    fn nested_json_arrays(heap: &mut Heap, depth: usize) -> Value {
        let data = |heap: &mut Heap, tag, fields| {
            heap_alloc(heap, HeapObject::Data { tag, fields }).unwrap()
        };
        let mut value = data(heap, 0, smallvec::smallvec![]); // JNull
        for _ in 0..depth {
            let nil = data(heap, crate::vm::TAG_NIL, smallvec::smallvec![]);
            let list = data(heap, crate::vm::TAG_CONS, smallvec::smallvec![value, nil]);
            value = data(heap, 5, smallvec::smallvec![list]); // JArray
        }
        value
    }

    #[test]
    fn nonfinite_charges_eagerly_collected_tail() {
        let mut heap = Heap::new();
        let infinity = heap_alloc(
            &mut heap,
            HeapObject::Data {
                tag: 3,
                fields: smallvec::smallvec![Value::Float(f64::INFINITY)],
            },
        )
        .unwrap();
        let list = alloc_list(&mut heap, vec![infinity; 4096]).unwrap();
        let array = heap_alloc(
            &mut heap,
            HeapObject::Data {
                tag: TAG_JARRAY,
                fields: smallvec::smallvec![list],
            },
        )
        .unwrap();
        heap.set_max_host_work(JSON_SERIALIZE_HOST_WORK + JSON_SERIALIZE_PER_KIB_HOST_WORK);
        assert!(
            json_to_string(&[array], &mut heap)
                .unwrap_err()
                .contains("host work")
        );
    }

    #[test]
    fn nonfinite_still_charges_the_serialized_prefix() {
        let mut heap = Heap::new();
        let text = string_arg(&mut heap, &"x".repeat(4096));
        let mut wrap = |tag, v| {
            heap_alloc(
                &mut heap,
                HeapObject::Data {
                    tag,
                    fields: smallvec::smallvec![v],
                },
            )
            .unwrap()
        };
        let prefix = wrap(TAG_JSTR, text);
        let infinity = wrap(3, Value::Float(f64::INFINITY));
        let list = alloc_list(&mut heap, vec![prefix, infinity]).unwrap();
        let array = heap_alloc(
            &mut heap,
            HeapObject::Data {
                tag: TAG_JARRAY,
                fields: smallvec::smallvec![list],
            },
        )
        .unwrap();
        heap.set_max_host_work(JSON_SERIALIZE_HOST_WORK);
        assert!(
            json_to_string(&[array], &mut heap)
                .unwrap_err()
                .contains("host work")
        );
    }

    #[test]
    fn json_to_string_rejects_deep_nesting_without_overflowing() {
        let mut heap = Heap::new();
        let shallow = nested_json_arrays(&mut heap, 100);
        assert!(json_to_string(&[shallow], &mut heap).is_ok());
        let deep = nested_json_arrays(&mut heap, 100_000);
        let err = json_to_string(&[deep], &mut heap).unwrap_err();
        assert!(err.contains("nesting"), "{err}");
    }

    #[test]
    fn json_parse_string() {
        let mut heap = Heap::new();
        let arg = string_arg(&mut heap, r#""hello""#);
        let result = success(json_parse(&[arg], &mut heap).unwrap(), &heap);
        // Should be a JStr Data node; roundtrip via json_to_string
        let str_result = success(json_to_string(&[result], &mut heap).unwrap(), &heap);
        assert_eq!(heap_string(str_result, &heap), r#""hello""#);
    }

    #[test]
    fn json_parse_integer() {
        let mut heap = Heap::new();
        let arg = string_arg(&mut heap, "42");
        let result = success(json_parse(&[arg], &mut heap).unwrap(), &heap);
        let str_result = success(json_to_string(&[result], &mut heap).unwrap(), &heap);
        assert_eq!(heap_string(str_result, &heap), "42");
    }

    #[test]
    fn json_parse_float() {
        let mut heap = Heap::new();
        let arg = string_arg(&mut heap, "3.14");
        let result = success(json_parse(&[arg], &mut heap).unwrap(), &heap);
        let str_result = success(json_to_string(&[result], &mut heap).unwrap(), &heap);
        let s = heap_string(str_result, &heap);
        // Should parse as a float and round-trip
        assert!(s.starts_with("3.14"));
    }

    #[test]
    fn json_parse_boolean() {
        let mut heap = Heap::new();
        let arg = string_arg(&mut heap, "true");
        let result = success(json_parse(&[arg], &mut heap).unwrap(), &heap);
        let str_result = success(json_to_string(&[result], &mut heap).unwrap(), &heap);
        assert_eq!(heap_string(str_result, &heap), "true");
    }

    #[test]
    fn json_parse_null() {
        let mut heap = Heap::new();
        let arg = string_arg(&mut heap, "null");
        let result = success(json_parse(&[arg], &mut heap).unwrap(), &heap);
        let str_result = success(json_to_string(&[result], &mut heap).unwrap(), &heap);
        assert_eq!(heap_string(str_result, &heap), "null");
    }

    #[test]
    fn json_parse_malformed() {
        let mut heap = Heap::new();
        let arg = string_arg(&mut heap, "{invalid json}");
        let result = json_parse(&[arg], &mut heap);
        failure(result.unwrap(), &heap, 0);
    }

    #[test]
    fn json_parse_type_error() {
        let mut heap = Heap::new();
        let result = json_parse(&[Value::Int(1)], &mut heap);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("expected String"));
    }

    #[test]
    fn json_parse_respects_host_work_limit() {
        let mut heap = Heap::new();
        heap.set_max_host_work(JSON_PARSE_HOST_WORK - 1);
        let arg = string_arg(&mut heap, "42");
        let result = json_parse(&[arg], &mut heap);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("host work budget exceeded"));
    }

    #[test]
    fn json_parse_charges_host_work() {
        let mut heap = Heap::new();
        let arg = string_arg(&mut heap, "42");
        json_parse(&[arg], &mut heap).unwrap();
        assert!(heap.host_work_used() >= JSON_PARSE_HOST_WORK);
    }

    #[test]
    fn json_roundtrip_object() {
        let mut heap = Heap::new();
        let input = r#"{"name":"Alice","age":30}"#;
        let arg = string_arg(&mut heap, input);
        let parsed = success(json_parse(&[arg], &mut heap).unwrap(), &heap);
        let str_result = success(json_to_string(&[parsed], &mut heap).unwrap(), &heap);
        let output = heap_string(str_result, &heap);
        // Re-parse and compare semantically
        let original: serde_json::Value = serde_json::from_str(input).unwrap();
        let roundtripped: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(original, roundtripped);
    }

    #[test]
    fn json_roundtrip_array() {
        let mut heap = Heap::new();
        let input = r#"[1,2,3]"#;
        let arg = string_arg(&mut heap, input);
        let parsed = success(json_parse(&[arg], &mut heap).unwrap(), &heap);
        let str_result = success(json_to_string(&[parsed], &mut heap).unwrap(), &heap);
        let output = heap_string(str_result, &heap);
        let original: serde_json::Value = serde_json::from_str(input).unwrap();
        let roundtripped: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(original, roundtripped);
    }

    #[test]
    fn json_roundtrip_nested() {
        let mut heap = Heap::new();
        let input = r#"{"list":[1,true,null],"nested":{"x":"y"}}"#;
        let arg = string_arg(&mut heap, input);
        let parsed = success(json_parse(&[arg], &mut heap).unwrap(), &heap);
        let str_result = success(json_to_string(&[parsed], &mut heap).unwrap(), &heap);
        let output = heap_string(str_result, &heap);
        let original: serde_json::Value = serde_json::from_str(input).unwrap();
        let roundtripped: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(original, roundtripped);
    }

    #[test]
    fn json_keys_checks_key_vector_against_memory_limit() {
        let mut heap = Heap::new();
        let arg = string_arg(&mut heap, r#"{"key":42}"#);
        let value = success(json_parse(&[arg], &mut heap).unwrap(), &heap);
        heap.set_max_bytes(1);
        let err = json_keys(&[value], &mut heap).unwrap_err();
        assert!(err.contains("json_keys: memory limit exceeded"), "{err}");
    }
}
