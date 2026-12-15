use super::*;
#[cfg(feature = "builtin-http")]
use crate::sendable::SendableValue;
#[cfg(feature = "builtin-json")]
use smallvec::smallvec;
use std::mem::size_of;

const TAG_JNULL: u16 = 0;
const TAG_JBOOL: u16 = 1;
const TAG_JINT: u16 = 2;
const TAG_JFLOAT: u16 = 3;
pub(super) const TAG_JSTR: u16 = 4;
pub(super) const TAG_JARRAY: u16 = 5;
pub(super) const TAG_JOBJECT: u16 = 6;

fn check_host_bytes(heap: &Heap, context: &str, bytes: usize) -> Result<(), String> {
    heap.ensure_can_allocate_bytes(bytes)
        .map_err(|e| format!("{context}: {e}"))
}

pub(super) fn reserve_value(
    heap: &Heap,
    context: &str,
    values: &mut Vec<Value>,
) -> Result<(), String> {
    if values.len() == values.capacity() {
        let capacity = values.len().saturating_mul(2).max(4);
        check_value_vec_capacity(heap, context, capacity)?;
        values
            .try_reserve_exact(capacity - values.len())
            .map_err(|_| format!("{context}: value vector allocation failed"))?;
    }
    Ok(())
}

fn check_value_vec_capacity(heap: &Heap, context: &str, len: usize) -> Result<(), String> {
    let bytes = len
        .checked_mul(size_of::<Value>())
        .ok_or_else(|| format!("{context}: value vector size overflow"))?;
    check_host_bytes(heap, context, bytes)
}

#[cfg(feature = "builtin-json")]
fn check_string_vec_capacity(heap: &Heap, context: &str, len: usize) -> Result<(), String> {
    let bytes = len
        .checked_mul(size_of::<String>())
        .ok_or_else(|| format!("{context}: string vector size overflow"))?;
    check_host_bytes(heap, context, bytes)
}

#[cfg(feature = "builtin-json")]
pub(crate) enum WriteError {
    NonFinite,
    Terminal(String),
}

#[cfg(feature = "builtin-json")]
impl From<String> for WriteError {
    fn from(message: String) -> Self {
        Self::Terminal(message)
    }
}

#[cfg(feature = "builtin-json")]
impl From<&str> for WriteError {
    fn from(message: &str) -> Self {
        Self::Terminal(message.into())
    }
}

#[cfg(feature = "builtin-json")]
fn check_json_output(heap: &Heap, context: &str, output: String) -> Result<String, WriteError> {
    check_host_bytes(
        heap,
        context,
        size_of::<HeapObject>().saturating_add(output.len()),
    )?;
    Ok(output)
}

fn json_float(n: &serde_json::Number) -> Result<f64, String> {
    n.as_f64()
        .ok_or_else(|| format!("json number not representable as f64: {n}"))
}

/// HTTP workers have no VM heap. Mirror json_to_hiko's constructors, including
/// the list inside JArray and the list of key/value pairs inside JObject.
#[cfg(feature = "builtin-http")]
pub(crate) fn json_value_to_sendable(val: &serde_json::Value) -> Result<SendableValue, String> {
    use SendableValue as S;
    use serde_json::Value as Json;

    let (tag, field) = match val {
        Json::Null => {
            return Ok(S::Data {
                tag: TAG_JNULL,
                fields: vec![],
            });
        }
        Json::Bool(b) => (TAG_JBOOL, S::Bool(*b)),
        Json::Number(n) => match n.as_i64() {
            Some(i) => (TAG_JINT, S::Int(i)),
            None => (TAG_JFLOAT, S::Float(json_float(n)?)),
        },
        Json::String(s) => (TAG_JSTR, S::String(s.as_str().into())),
        Json::Array(values) => {
            let items = values
                .iter()
                .map(json_value_to_sendable)
                .collect::<Result<_, _>>()?;
            (TAG_JARRAY, S::List(items))
        }
        Json::Object(map) => {
            let mut pairs = Vec::with_capacity(map.len());
            for (key, value) in map {
                pairs.push(S::Tuple(vec![
                    S::String(key.as_str().into()),
                    json_value_to_sendable(value)?,
                ]));
            }
            (TAG_JOBJECT, S::List(pairs))
        }
    };
    Ok(S::Data {
        tag,
        fields: vec![field],
    })
}

#[cfg(feature = "builtin-json")]
pub(crate) fn json_to_hiko(val: &serde_json::Value, heap: &mut Heap) -> Result<Value, String> {
    match val {
        serde_json::Value::Null => heap_alloc(
            heap,
            HeapObject::Data {
                tag: TAG_JNULL,
                fields: smallvec![],
            },
        ),
        serde_json::Value::Bool(b) => heap_alloc(
            heap,
            HeapObject::Data {
                tag: TAG_JBOOL,
                fields: smallvec![Value::Bool(*b)],
            },
        ),
        serde_json::Value::Number(n) => {
            let (tag, field) = match n.as_i64() {
                Some(i) => (TAG_JINT, Value::Int(i)),
                None => (TAG_JFLOAT, Value::Float(json_float(n)?)),
            };
            heap_alloc(
                heap,
                HeapObject::Data {
                    tag,
                    fields: smallvec![field],
                },
            )
        }
        serde_json::Value::String(s) => {
            let sv = heap_alloc(heap, HeapObject::String(s.as_str().into()))?;
            heap_alloc(
                heap,
                HeapObject::Data {
                    tag: TAG_JSTR,
                    fields: smallvec![sv],
                },
            )
        }
        serde_json::Value::Array(arr) => {
            check_value_vec_capacity(heap, "json_parse", arr.len())?;
            let mut elems = Vec::with_capacity(arr.len());
            for v in arr {
                elems.push(json_to_hiko(v, heap)?);
            }
            let list = alloc_list(heap, elems)?;
            heap_alloc(
                heap,
                HeapObject::Data {
                    tag: TAG_JARRAY,
                    fields: smallvec![list],
                },
            )
        }
        serde_json::Value::Object(map) => {
            check_value_vec_capacity(heap, "json_parse", map.len())?;
            let mut pairs = Vec::with_capacity(map.len());
            for (k, v) in map {
                let key = heap_alloc(heap, HeapObject::String(k.as_str().into()))?;
                let val = json_to_hiko(v, heap)?;
                pairs.push(heap_alloc(heap, HeapObject::Tuple(smallvec![key, val]))?);
            }
            let list = alloc_list(heap, pairs)?;
            heap_alloc(
                heap,
                HeapObject::Data {
                    tag: TAG_JOBJECT,
                    fields: smallvec![list],
                },
            )
        }
    }
}

#[cfg(feature = "builtin-json")]
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            c if c < '\u{20}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Maximum nesting of arrays and objects accepted by `json_to_string`.
///
/// Serialization recurses on the native stack, so values built in Hiko need
/// a bound. It matches the recursion limit `serde_json` applies when parsing,
/// so any value that can be serialized can also be parsed back.
#[cfg(feature = "builtin-json")]
const MAX_JSON_DEPTH: usize = 128;

#[cfg(feature = "builtin-json")]
pub(crate) fn hiko_to_json_string(
    val: Value,
    heap: &Heap,
    written: &mut usize,
) -> Result<String, WriteError> {
    json_string_at_depth(val, heap, 0, written)
}

#[cfg(feature = "builtin-json")]
fn json_string_at_depth(
    val: Value,
    heap: &Heap,
    depth: usize,
    written: &mut usize,
) -> Result<String, WriteError> {
    let before = *written;
    let result = match val {
        Value::Heap(r) => match heap.get(r).map_err(|e| e.to_string())? {
            HeapObject::Data { tag, fields } => match *tag {
                TAG_JNULL => check_json_output(heap, "json_to_string", "null".into()),
                TAG_JBOOL => match fields.first() {
                    Some(Value::Bool(b)) => {
                        check_json_output(heap, "json_to_string", b.to_string())
                    }
                    _ => Err("json_to_string: malformed JBool".into()),
                },
                TAG_JINT => match fields.first() {
                    Some(Value::Int(n)) => check_json_output(heap, "json_to_string", n.to_string()),
                    _ => Err("json_to_string: malformed JInt".into()),
                },
                TAG_JFLOAT => match fields.first() {
                    Some(Value::Float(f)) if !f.is_finite() => Err(WriteError::NonFinite),
                    Some(Value::Float(f)) => {
                        check_json_output(heap, "json_to_string", f.to_string())
                    }
                    _ => Err("json_to_string: malformed JFloat".into()),
                },
                TAG_JSTR => match fields.first() {
                    Some(Value::Heap(sr)) => match heap.get(*sr).map_err(|e| e.to_string())? {
                        HeapObject::String(s) => {
                            check_json_output(heap, "json_to_string", json_escape(s))
                        }
                        _ => Err("json_to_string: malformed JStr".into()),
                    },
                    _ => Err("json_to_string: malformed JStr".into()),
                },
                TAG_JARRAY | TAG_JOBJECT if depth >= MAX_JSON_DEPTH => {
                    Err(format!("json_to_string: nesting exceeds {MAX_JSON_DEPTH} levels").into())
                }
                TAG_JARRAY => {
                    let list_val = fields.first().copied().unwrap_or(Value::Unit);
                    let elems = collect_list(heap, list_val)?;
                    // Collection visits every cell, even if the first value is
                    // non-finite. Success replaces this with the exact output size.
                    *written = written.saturating_add(elems.len());
                    check_string_vec_capacity(heap, "json_to_string", elems.len())?;
                    let items: Result<Vec<String>, WriteError> = elems
                        .into_iter()
                        .map(|v| json_string_at_depth(v, heap, depth + 1, written))
                        .collect();
                    check_json_output(heap, "json_to_string", format!("[{}]", items?.join(",")))
                }
                TAG_JOBJECT => {
                    let list_val = fields.first().copied().unwrap_or(Value::Unit);
                    let pairs = collect_list(heap, list_val)?;
                    *written = written.saturating_add(pairs.len());
                    check_string_vec_capacity(heap, "json_to_string", pairs.len())?;
                    let mut entries = Vec::with_capacity(pairs.len());
                    for pair_val in pairs {
                        match pair_val {
                            Value::Heap(tr) => match heap.get(tr).map_err(|e| e.to_string())? {
                                HeapObject::Tuple(pair) if pair.len() == 2 => {
                                    let key = match pair[0] {
                                        Value::Heap(kr) => {
                                            match heap.get(kr).map_err(|e| e.to_string())? {
                                                HeapObject::String(s) => json_escape(s),
                                                _ => return Err("json_to_string: bad key".into()),
                                            }
                                        }
                                        _ => return Err("json_to_string: bad key".into()),
                                    };
                                    *written = written.saturating_add(key.len()).saturating_add(1);
                                    let val_str =
                                        json_string_at_depth(pair[1], heap, depth + 1, written)?;
                                    entries.push(format!("{key}:{val_str}"));
                                }
                                _ => return Err("json_to_string: bad object entry".into()),
                            },
                            _ => return Err("json_to_string: bad object entry".into()),
                        }
                    }
                    check_json_output(heap, "json_to_string", format!("{{{}}}", entries.join(",")))
                }
                _ => Err(format!("json_to_string: unknown tag {tag}").into()),
            },
            _ => Err("json_to_string: expected json value".into()),
        },
        _ => Err("json_to_string: expected json value".into()),
    };
    if let Ok(text) = &result {
        // Completed containers already include their children.
        *written = before.saturating_add(text.len());
    }
    result
}
