use super::*;
use crate::io_backend::{HttpResponseFormat as Format, IoRequest, IoResult};
use hiko_builtin_meta::{ClientError as Error, HeaderPosition};
use hiko_common::{HeaderName, HeaderValue, Uri};

pub(crate) fn entries() -> &'static [(&'static str, BuiltinFn)] {
    &[
        ("http_get", |args, heap| {
            direct(args, heap, "http_get", Format::Text)
        }),
        ("http", |args, heap| {
            direct(args, heap, "http", Format::Text)
        }),
        ("http_json", |args, heap| {
            direct(args, heap, "http_json", Format::Json)
        }),
        ("http_msgpack", |args, heap| {
            direct(args, heap, "http_msgpack", Format::Msgpack)
        }),
        ("http_bytes", |args, heap| {
            direct(args, heap, "http_bytes", Format::Bytes)
        }),
        ("http_header_bytes", |args, heap| lookup(args, heap, false)),
        ("http_header_text", |args, heap| lookup(args, heap, true)),
    ]
}

/// One admission path, before either blocking dispatch or worker submission.
pub(crate) fn prepare(
    args: &[Value],
    heap: &mut Heap,
    name: &str,
    format: Format,
) -> Result<Result<IoRequest, Error>, String> {
    let grants = heap.http_allowed_hosts_by_builtin();
    let allowed = if grants.is_empty() {
        heap.http_allowed_hosts()
    } else {
        grants
            .get(name)
            .ok_or_else(|| format!("builtin '{name}' has no HTTP permission"))?
    };
    let request = if name == "http_get" {
        None
    } else {
        Some(http_args::extract_http_arg_refs(args, heap, name)?)
    };
    let raw = match &request {
        None => extract_string_arg(args, heap, name)?,
        Some(r) => r.url(heap)?.into(),
    };
    let Ok(url) = raw.parse::<Uri>() else {
        return Ok(Err(Error::InvalidRequest));
    };
    let Ok(host) = hiko_common::uri_host(&url, &raw) else {
        return Ok(Err(Error::InvalidRequest));
    };
    if (!grants.is_empty() || !allowed.is_empty()) && !allowed.contains(&host) {
        return Err(format!("{name}: host '{host}' not in allowed hosts"));
    }
    // http::Uri accepts an authority with a non-numeric or overflowing port.
    if url.authority().is_some_and(|authority| {
        let endpoint = authority.as_str().rsplit('@').next().unwrap_or_default();
        endpoint.len() > authority.host().len() && authority.port_u16().is_none()
    }) {
        return Ok(Err(Error::InvalidRequest));
    }
    let timeouts = heap.io_limits().http_timeouts();
    let Some(request) = request else {
        return Ok(Ok(IoRequest::HttpGet {
            url,
            max_response: heap.http_response_limit(),
            timeouts,
        }));
    };
    let method = request.method(heap)?.to_ascii_uppercase();
    if !matches!(
        method.as_str(),
        "GET" | "HEAD" | "DELETE" | "POST" | "PATCH" | "PUT"
    ) {
        return Ok(Err(Error::InvalidRequest));
    }
    let mut headers = Vec::new();
    for (key, value) in request.headers(heap)? {
        if HeaderName::from_bytes(key.as_bytes()).is_err()
            || HeaderValue::from_bytes(value.as_bytes()).is_err()
        {
            return Ok(Err(Error::InvalidHeader));
        }
        headers.push((key.to_owned(), value.to_owned()));
    }
    heap.charge_io_bytes(request.body_len() as u64)
        .map_err(|e| format!("{name}: {e}"))?;
    let body = request.body(heap)?.to_owned();
    Ok(Ok(IoRequest::Http {
        method,
        url,
        headers,
        body,
        format,
        max_response: heap.http_response_limit(),
        timeouts,
    }))
}

fn direct(args: &[Value], heap: &mut Heap, name: &str, format: Format) -> Result<Value, String> {
    let request = match prepare(args, heap, name, format)? {
        Ok(r) => r,
        Err(e) => return crate::outcome::alloc(heap, Err(e)),
    };
    match crate::io_backend::execute_io_request(request) {
        IoResult::Err(message) => Err(message),
        IoResult::Ok { value, io_bytes } => {
            heap.charge_io_bytes(io_bytes)
                .map_err(|e| format!("{name}: {e}"))?;
            crate::sendable::deserialize(&value, heap).map_err(|e| e.to_string())
        }
    }
}

fn pair(heap: &Heap, value: Value) -> Result<(Value, Value), String> {
    if let Value::Heap(r) = value
        && let HeapObject::Tuple(t) = heap.get(r).map_err(|e| e.to_string())?
        && let [a, b] = t.as_slice()
    {
        return Ok((*a, *b));
    }
    Err("HTTP headers: expected pair".into())
}

fn lookup(args: &[Value], heap: &mut Heap, text: bool) -> Result<Value, String> {
    let name = if text {
        "http_header_text"
    } else {
        "http_header_bytes"
    };
    let (key, mut list) = pair(heap, args[0])?;
    let key = extract_string_arg(&[key], heap, name)?;
    charge(heap, name, host_work(1, 1, key.len()))?;
    let mut values = Vec::new();
    loop {
        let Value::Heap(r) = list else {
            return Err(format!("{name}: expected header list"));
        };
        let HeapObject::Data { tag, fields } = heap.get(r).map_err(|e| e.to_string())? else {
            return Err(format!("{name}: expected header list"));
        };
        if *tag == crate::vm::TAG_NIL && fields.is_empty() {
            break;
        }
        let [item, tail] = fields.as_slice() else {
            return Err(format!("{name}: invalid list cell"));
        };
        if *tag != crate::vm::TAG_CONS {
            return Err(format!("{name}: invalid list tag"));
        }
        list = *tail;
        let (header, value) = pair(heap, *item)?;
        let header = extract_string_arg(&[header], heap, name)?;
        charge(heap, name, host_work(1, 1, header.len()))?;
        if !key.eq_ignore_ascii_case(&header) {
            continue;
        }
        let Value::Heap(r) = value else {
            return Err(format!("{name}: expected Bytes"));
        };
        let HeapObject::Bytes(bytes) = heap.get(r).map_err(|e| e.to_string())? else {
            return Err(format!("{name}: expected Bytes"));
        };
        let bytes = bytes.clone();
        charge(heap, name, host_work(1, 1, bytes.len()))?;
        json_value::reserve_value(heap, name, &mut values)?;
        if text {
            match strict_utf8(&bytes) {
                Ok(s) => {
                    heap.ensure_can_allocate_bytes(s.len())
                        .map_err(|e| format!("{name}: {e}"))?;
                    values.push(heap_alloc(heap, HeapObject::String(s.into()))?);
                }
                Err(byte_offset) => {
                    return crate::outcome::alloc(
                        heap,
                        Err(Error::HeaderInvalidUtf8(HeaderPosition {
                            byte_offset,
                            value_index: values.len() as i64,
                        })),
                    );
                }
            }
        } else {
            values.push(value);
        }
    }
    let list = alloc_list(heap, values)?;
    if text {
        crate::outcome::alloc(heap, Ok::<_, Error>(list))
    } else {
        Ok(list)
    }
}
