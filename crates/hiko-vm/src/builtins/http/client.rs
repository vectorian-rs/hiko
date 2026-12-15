use super::*;
use crate::io_backend::{HttpResponseFormat as Format, IoRequest};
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
    let allowed = heap.http_host_grant(name)?;
    let [Value::Heap(arg)] = args else {
        return Err(format!("{name}: expected HTTP argument"));
    };
    let (raw, request) = if name == "http_get" {
        (extract_string_arg(args, heap, name)?, None)
    } else {
        let HeapObject::Tuple(fields) = heap.get(*arg).map_err(|e| e.to_string())? else {
            return Err(format!("{name}: expected HTTP request"));
        };
        let [method, url, headers, body] = fields.as_slice() else {
            return Err(format!("{name}: expected four request fields"));
        };
        (
            extract_string_arg(&[*url], heap, name)?,
            Some((*method, *headers, *body)),
        )
    };
    let Ok(url) = raw.parse::<Uri>() else {
        return Ok(Err(Error::InvalidRequest));
    };
    let Ok(host) = hiko_common::uri_host(&url, &raw) else {
        return Ok(Err(Error::InvalidRequest));
    };
    if allowed.is_some_and(|hosts| !hosts.contains(&host)) {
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
    let Some((method, mut list, body)) = request else {
        return Ok(Ok(IoRequest::HttpGet {
            url,
            max_response: heap.http_response_limit(),
            timeouts,
        }));
    };
    let method = extract_string_arg(&[method], heap, name)?.to_ascii_uppercase();
    if !matches!(
        method.as_str(),
        "GET" | "HEAD" | "DELETE" | "POST" | "PATCH" | "PUT"
    ) {
        return Ok(Err(Error::InvalidRequest));
    }
    let mut has_length = false;
    let mut headers = Vec::new();
    let mut string_bytes = 0usize;
    let header_storage = |capacity: usize| capacity.saturating_mul(size_of::<(String, String)>());
    while let Some((key, value)) = next_header(heap, &mut list)? {
        let key = extract_string_arg(&[key], heap, name)?;
        let value = extract_string_arg(&[value], heap, name)?;
        let bytes = key.len().saturating_add(value.len());
        charge(heap, name, host_work(1, 1, bytes))?;
        string_bytes = string_bytes.saturating_add(bytes);
        let capacity = if headers.len() == headers.capacity() {
            headers.len().saturating_mul(2).max(4)
        } else {
            headers.capacity()
        };
        heap.ensure_can_allocate_bytes(string_bytes.saturating_add(header_storage(capacity)))
            .map_err(|e| format!("{name}: {e}"))?;
        if HeaderName::from_bytes(key.as_bytes()).is_err()
            || HeaderValue::from_bytes(value.as_bytes()).is_err()
            || (key.eq_ignore_ascii_case("content-length")
                && (std::mem::replace(&mut has_length, true) || value.parse::<u64>().is_err()))
        {
            return Ok(Err(Error::InvalidHeader));
        }
        headers
            .try_reserve_exact(capacity - headers.len())
            .map_err(|_| format!("{name}: header allocation failed"))?;
        headers.push((key.to_string(), value.to_string()));
    }
    let supplied = extract_string_arg(&[body], heap, name)?;
    // dispatch_counted sends a body only for these methods.
    let body = match method.as_str() {
        "POST" | "PATCH" | "PUT" => &*supplied,
        _ => "",
    };
    heap.ensure_can_allocate_bytes(
        string_bytes
            .saturating_add(header_storage(headers.capacity()))
            .saturating_add(body.len()),
    )
    .map_err(|e| format!("{name}: {e}"))?;
    let max_response = heap.http_response_limit();
    heap.charge_io_bytes(body.len() as u64)
        .map_err(|e| format!("{name}: {e}"))?;
    let body = body.to_string();
    Ok(Ok(IoRequest::Http {
        method,
        url,
        headers,
        reservation: (!body.is_empty()).then(|| {
            crate::io_backend::UploadReservation::new(heap.io_budget().cloned(), body.len() as u64)
        }),
        body,
        format,
        max_response,
        timeouts,
    }))
}

fn direct(args: &[Value], heap: &mut Heap, name: &str, format: Format) -> Result<Value, String> {
    let request = match prepare(args, heap, name, format)? {
        Ok(r) => r,
        Err(e) => return crate::outcome::alloc(heap, Err(e)),
    };
    let value = crate::io_backend::execute_io_request(request).deliver(heap, Some(name))?;
    crate::sendable::deserialize(&value, heap).map_err(|e| e.to_string())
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

// Walk both header lists in place. In particular do not materialize request
// headers before host authorization, or truncate a malformed list to a prefix.
fn next_header(heap: &Heap, list: &mut Value) -> Result<Option<(Value, Value)>, String> {
    let Value::Heap(r) = *list else {
        return Err("HTTP headers: expected list".into());
    };
    let HeapObject::Data { tag, fields } = heap.get(r).map_err(|e| e.to_string())? else {
        return Err("HTTP headers: expected list".into());
    };
    match (*tag, fields.as_slice()) {
        (crate::vm::TAG_NIL, []) => Ok(None),
        (crate::vm::TAG_CONS, [item, tail]) => {
            *list = *tail;
            pair(heap, *item).map(Some)
        }
        _ => Err("HTTP headers: invalid list cell".into()),
    }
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
    while let Some((header, value)) = next_header(heap, &mut list)? {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtins::test_helpers::{failure, string_arg, success, tuple2};

    #[test]
    fn refused_upload_returns_the_whole_reservation() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        for legacy_backend in [false, true] {
            let mut heap = Heap::new();
            heap.set_max_io_bytes(4);
            let method = string_arg(&mut heap, "POST");
            let url = string_arg(&mut heap, &format!("http://{addr}/"));
            let headers = alloc_list(&mut heap, vec![]).unwrap();
            let arg = heap_alloc(
                &mut heap,
                HeapObject::Tuple(smallvec::smallvec![method, url, headers, method]),
            )
            .unwrap();
            let request = prepare(&[arg], &mut heap, "http", Format::Text)
                .unwrap()
                .unwrap();
            assert_eq!(heap.remaining_io_bytes(), Some(0));
            if legacy_backend {
                // The backend did not report how much it sent. Dropping
                // the request must not replenish the shared quota.
                drop(request);
                assert_eq!(heap.remaining_io_bytes(), Some(0));
                continue;
            } else {
                let completion = crate::io_backend::execute_io_request(request);
                completion.deliver(&mut heap, Some("http")).unwrap();
                assert_eq!(heap.io_bytes_used(), 0);
            }
            assert_eq!(heap.remaining_io_bytes(), Some(4));
        }
    }

    #[test]
    fn only_sent_request_bodies_consume_io_budget() {
        for method in ["GET", "HEAD", "DELETE", "POST", "PATCH", "PUT"] {
            let mut heap = Heap::new();
            heap.set_max_io_bytes(0);
            let verb = string_arg(&mut heap, method);
            let url = string_arg(&mut heap, "https://example.invalid/");
            let headers = alloc_list(&mut heap, vec![]).unwrap();
            let arg = heap_alloc(
                &mut heap,
                HeapObject::Tuple(smallvec::smallvec![verb, url, headers, verb]),
            )
            .unwrap();
            let result = prepare(&[arg], &mut heap, "http", Format::Text);
            if matches!(method, "GET" | "HEAD" | "DELETE") {
                assert!(matches!(result, Ok(Ok(IoRequest::Http { body, .. })) if body.is_empty()));
            } else {
                assert!(result.unwrap_err().contains("io limit exceeded"));
            }
        }
    }

    #[test]
    fn request_checks_authority_before_walking_or_owning_headers() {
        use smallvec::smallvec;
        let mut heap = Heap::new();
        let method = string_arg(&mut heap, "POST");
        let url = string_arg(&mut heap, "https://example.invalid/");
        let field = tuple2(&mut heap, method, method);
        let list = heap_alloc(
            &mut heap,
            HeapObject::Data {
                tag: crate::vm::TAG_CONS,
                fields: smallvec![field, Value::Unit],
            },
        )
        .unwrap();
        let arg = heap_alloc(
            &mut heap,
            HeapObject::Tuple(smallvec![method, url, list, method]),
        )
        .unwrap();
        let refusal = |heap: &mut Heap| {
            prepare(&[arg], heap, "http", Format::Text).expect_err("terminal refusal")
        };
        heap.set_http_allowed_hosts(vec!["different.invalid".into()]);
        heap.set_max_bytes(heap.live_bytes());
        assert!(refusal(&mut heap).contains("not in allowed hosts"));
        heap.set_http_allowed_hosts(vec!["example.invalid".into()]);
        assert!(refusal(&mut heap).contains("memory limit"));
        heap.set_max_bytes(4096);
        assert!(refusal(&mut heap).contains("expected list"));
        assert_eq!(heap.io_bytes_used(), 0);
    }

    #[test]
    fn header_lookup_roots_both_outcomes_and_respects_limits() {
        for bytes in [&b"valid"[..], &b"a\xff"[..]] {
            let mut heap = Heap::new();
            heap.set_max_io_bytes(0);
            let name = string_arg(&mut heap, "x");
            let value = heap_alloc(&mut heap, HeapObject::Bytes(bytes.into())).unwrap();
            let pair = tuple2(&mut heap, name, value);
            let headers = alloc_list(&mut heap, vec![pair]).unwrap();
            let arg = tuple2(&mut heap, name, headers);
            heap.set_max_bytes(heap.live_bytes());
            for text in [false, true] {
                assert!(
                    lookup(&[arg], &mut heap, text)
                        .unwrap_err()
                        .contains("memory limit")
                );
            }
            heap.set_max_bytes(4096);
            let result = lookup(&[arg], &mut heap, true).unwrap();
            let Value::Heap(root) = result else {
                panic!("expected Result")
            };
            heap.collect(std::iter::once(root));
            if bytes == b"valid" {
                let list = success(result, &heap);
                assert_eq!(
                    crate::builtins::test_helpers::collect_string_list(list, &heap),
                    ["valid"]
                );
            } else {
                let [Value::Heap(record)] = failure(result, &heap, 6) else {
                    panic!("expected HeaderInvalidUtf8")
                };
                let HeapObject::Tuple(fields) = heap.get(*record).unwrap() else {
                    panic!("expected record")
                };
                assert!(matches!(fields.as_slice(), [Value::Int(1), Value::Int(0)]));
            }
        }
    }
}
