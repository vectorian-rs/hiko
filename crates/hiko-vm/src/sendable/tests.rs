use super::*;
use crate::heap::Heap;
use crate::value::HeapObject;
use smallvec::smallvec;
use std::sync::Arc;

fn round_trip(value: Value, heap: &Heap) -> Value {
    let sendable = serialize(value, heap).expect("serialize failed");
    let mut new_heap = Heap::new();
    deserialize(&sendable, &mut new_heap).unwrap()
}

#[test]
fn sendable_host_work_scales_with_payload_bytes() {
    let small = SendableValue::Bytes(Arc::from([0_u8; 1]));
    let large = SendableValue::Bytes(Arc::from([0_u8; 2048]));
    assert!(host_work_for_sendable(&large) > host_work_for_sendable(&small));
}

#[test]
fn test_int() {
    let heap = Heap::new();
    match round_trip(Value::Int(42), &heap) {
        Value::Int(42) => {}
        other => panic!("expected Int(42), got {:?}", other),
    }
}

#[test]
fn test_float() {
    let heap = Heap::new();
    let value = 314.0_f64 / 100.0;
    match round_trip(Value::Float(value), &heap) {
        Value::Float(f) => assert!((f - value).abs() < 1e-10),
        other => panic!("expected Float, got {:?}", other),
    }
}

#[test]
fn test_pid() {
    let heap = Heap::new();
    match round_trip(Value::Pid(42), &heap) {
        Value::Pid(42) => {}
        other => panic!("expected Pid(42), got {:?}", other),
    }
}

#[test]
fn test_bool() {
    let heap = Heap::new();
    match round_trip(Value::Bool(true), &heap) {
        Value::Bool(true) => {}
        other => panic!("expected Bool(true), got {:?}", other),
    }
}

#[test]
fn test_char() {
    let heap = Heap::new();
    match round_trip(Value::Char('X'), &heap) {
        Value::Char('X') => {}
        other => panic!("expected Char('X'), got {:?}", other),
    }
}

#[test]
fn test_unit() {
    let heap = Heap::new();
    match round_trip(Value::Unit, &heap) {
        Value::Unit => {}
        other => panic!("expected Unit, got {:?}", other),
    }
}

#[test]
fn test_string() {
    let mut heap = Heap::new();
    let s = Value::Heap(
        heap.alloc(HeapObject::String("hello world".into()))
            .unwrap(),
    );
    let sendable = serialize(s, &heap).unwrap();
    let mut new_heap = Heap::new();
    let result = deserialize(&sendable, &mut new_heap).unwrap();
    match result {
        Value::Heap(r) => match new_heap.get(r) {
            Ok(HeapObject::String(s)) => assert_eq!(&**s, "hello world"),
            other => panic!("expected String, got {:?}", other),
        },
        other => panic!("expected Heap, got {:?}", other),
    }
}

#[test]
fn test_bytes() {
    let mut heap = Heap::new();
    let b = Value::Heap(heap.alloc(HeapObject::Bytes(vec![1, 2, 3].into())).unwrap());
    let sendable = serialize(b, &heap).unwrap();
    let mut new_heap = Heap::new();
    let result = deserialize(&sendable, &mut new_heap).unwrap();
    match result {
        Value::Heap(r) => match new_heap.get(r) {
            Ok(HeapObject::Bytes(b)) => assert_eq!(&**b, &[1, 2, 3]),
            other => panic!("expected Bytes, got {:?}", other),
        },
        other => panic!("expected Heap, got {:?}", other),
    }
}

#[test]
fn test_tuple() {
    let mut heap = Heap::new();
    let t = Value::Heap(
        heap.alloc(HeapObject::Tuple(smallvec![
            Value::Int(1),
            Value::Bool(true)
        ]))
        .unwrap(),
    );
    let sendable = serialize(t, &heap).unwrap();
    let mut new_heap = Heap::new();
    let result = deserialize(&sendable, &mut new_heap).unwrap();
    match result {
        Value::Heap(r) => match new_heap.get(r) {
            Ok(HeapObject::Tuple(fields)) => {
                assert_eq!(fields.len(), 2);
                assert!(matches!(fields[0], Value::Int(1)));
                assert!(matches!(fields[1], Value::Bool(true)));
            }
            other => panic!("expected Tuple, got {:?}", other),
        },
        other => panic!("expected Heap, got {:?}", other),
    }
}

#[test]
fn test_list() {
    let mut heap = Heap::new();
    // Build [1, 2, 3]
    let nil = Value::Heap(
        heap.alloc(HeapObject::Data {
            tag: TAG_NIL,
            fields: smallvec![],
        })
        .unwrap(),
    );
    let c3 = Value::Heap(
        heap.alloc(HeapObject::Data {
            tag: TAG_CONS,
            fields: smallvec![Value::Int(3), nil],
        })
        .unwrap(),
    );
    let c2 = Value::Heap(
        heap.alloc(HeapObject::Data {
            tag: TAG_CONS,
            fields: smallvec![Value::Int(2), c3],
        })
        .unwrap(),
    );
    let c1 = Value::Heap(
        heap.alloc(HeapObject::Data {
            tag: TAG_CONS,
            fields: smallvec![Value::Int(1), c2],
        })
        .unwrap(),
    );

    let sendable = serialize(c1, &heap).unwrap();

    // Verify it serialized as a flat list
    match &sendable {
        SendableValue::List(items) => {
            assert_eq!(items.len(), 3);
        }
        other => panic!("expected List, got {:?}", other),
    }

    // Deserialize into new heap and verify
    let mut new_heap = Heap::new();
    let result = deserialize(&sendable, &mut new_heap).unwrap();
    // Walk the cons-list
    let mut cur = result;
    let mut values = vec![];
    loop {
        match cur {
            Value::Heap(r) => match new_heap.get(r).unwrap() {
                HeapObject::Data { tag, .. } if *tag == TAG_NIL => break,
                HeapObject::Data { tag, fields } if *tag == TAG_CONS => {
                    if let Value::Int(n) = fields[0] {
                        values.push(n);
                    }
                    cur = fields[1];
                }
                _ => panic!("bad list"),
            },
            _ => panic!("bad list"),
        }
    }
    assert_eq!(values, vec![1, 2, 3]);
}

#[test]
fn test_data() {
    let mut heap = Heap::new();
    // Some(42) — tag 1, one field
    let data = Value::Heap(
        heap.alloc(HeapObject::Data {
            tag: 1,
            fields: smallvec![Value::Int(42)],
        })
        .unwrap(),
    );
    let sendable = serialize(data, &heap).unwrap();
    let mut new_heap = Heap::new();
    let result = deserialize(&sendable, &mut new_heap).unwrap();
    match result {
        Value::Heap(r) => match new_heap.get(r) {
            Ok(HeapObject::Data { tag, fields }) => {
                assert_eq!(*tag, 1);
                assert_eq!(fields.len(), 1);
                assert!(matches!(fields[0], Value::Int(42)));
            }
            other => panic!("expected Data, got {:?}", other),
        },
        other => panic!("expected Heap, got {:?}", other),
    }
}

#[test]
fn test_nested_tuple_with_string() {
    let mut heap = Heap::new();
    let s = Value::Heap(heap.alloc(HeapObject::String("hello".into())).unwrap());
    let t = Value::Heap(
        heap.alloc(HeapObject::Tuple(smallvec![Value::Int(1), s]))
            .unwrap(),
    );
    let sendable = serialize(t, &heap).unwrap();

    // Verify Arc<str> in serialized form
    match &sendable {
        SendableValue::Tuple(fields) => {
            assert!(matches!(&fields[1], SendableValue::String(s) if &**s == "hello"));
        }
        _ => panic!("expected Tuple"),
    }
}

#[test]
fn test_closure_round_trips_with_captures() {
    let mut heap = Heap::new();
    let s = Value::Heap(heap.alloc(HeapObject::String("cap".into())).unwrap());
    let closure = Value::Heap(
        heap.alloc(HeapObject::Closure {
            proto_idx: 3,
            captures: Arc::from(vec![Value::Int(7), s].into_boxed_slice()),
        })
        .unwrap(),
    );
    let mut new_heap = Heap::new();
    let back = deserialize(&serialize(closure, &heap).unwrap(), &mut new_heap).unwrap();
    let Value::Heap(r) = back else {
        panic!("expected heap closure, got {back:?}");
    };
    match new_heap.get(r).unwrap() {
        HeapObject::Closure {
            proto_idx,
            captures,
        } => {
            assert_eq!(*proto_idx, 3);
            assert!(matches!(captures[0], Value::Int(7)));
            let Value::Heap(sr) = captures[1] else {
                panic!("expected string capture");
            };
            assert!(matches!(new_heap.get(sr).unwrap(), HeapObject::String(t) if &**t == "cap"));
        }
        _ => panic!("expected Closure"),
    }
}

#[test]
fn test_rng_rejected() {
    let mut heap = Heap::new();
    let rng = Value::Heap(heap.alloc(HeapObject::Rng { state: 0, inc: 1 }).unwrap());
    let result = serialize(rng, &heap);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("Rng"));
}

#[test]
fn test_builtin() {
    let heap = Heap::new();
    assert!(matches!(
        round_trip(Value::Builtin(5), &heap),
        Value::Builtin(5)
    ));
}

#[test]
fn test_empty_list() {
    let mut heap = Heap::new();
    let nil = Value::Heap(
        heap.alloc(HeapObject::Data {
            tag: TAG_NIL,
            fields: smallvec![],
        })
        .unwrap(),
    );
    let sendable = serialize(nil, &heap).unwrap();
    match &sendable {
        SendableValue::List(items) => assert!(items.is_empty()),
        other => panic!("expected empty List, got {:?}", other),
    }
}

#[test]
fn test_list_with_strings() {
    let mut heap = Heap::new();
    let s1 = Value::Heap(heap.alloc(HeapObject::String("a".into())).unwrap());
    let s2 = Value::Heap(heap.alloc(HeapObject::String("b".into())).unwrap());
    let nil = Value::Heap(
        heap.alloc(HeapObject::Data {
            tag: TAG_NIL,
            fields: smallvec![],
        })
        .unwrap(),
    );
    let c2 = Value::Heap(
        heap.alloc(HeapObject::Data {
            tag: TAG_CONS,
            fields: smallvec![s2, nil],
        })
        .unwrap(),
    );
    let c1 = Value::Heap(
        heap.alloc(HeapObject::Data {
            tag: TAG_CONS,
            fields: smallvec![s1, c2],
        })
        .unwrap(),
    );

    let sendable = serialize(c1, &heap).unwrap();
    match &sendable {
        SendableValue::List(items) => {
            assert_eq!(items.len(), 2);
            assert!(matches!(&items[0], SendableValue::String(s) if &**s == "a"));
            assert!(matches!(&items[1], SendableValue::String(s) if &**s == "b"));
        }
        other => panic!("expected List, got {:?}", other),
    }
}

#[test]
fn test_closure_capturing_rng_rejected() {
    let mut heap = Heap::new();
    let rng = Value::Heap(heap.alloc(HeapObject::Rng { state: 0, inc: 1 }).unwrap());
    let closure = Value::Heap(
        heap.alloc(HeapObject::Closure {
            proto_idx: 0,
            captures: Arc::from(vec![rng].into_boxed_slice()),
        })
        .unwrap(),
    );
    let t = Value::Heap(
        heap.alloc(HeapObject::Tuple(smallvec![Value::Int(1), closure]))
            .unwrap(),
    );
    let result = serialize(t, &heap);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("Rng"));
}

/// Run `f` on a thread with a small stack, so that a walk that recurses
/// once per level fails the test instead of passing on a large main stack.
fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap()
}

fn nested_data(heap: &mut Heap, depth: usize) -> Value {
    let mut value = Value::Int(0);
    for _ in 0..depth {
        value = Value::Heap(
            heap.alloc(HeapObject::Data {
                tag: 1,
                fields: smallvec![value],
            })
            .unwrap(),
        );
    }
    value
}

#[test]
fn test_shared_dag_fails_fast_with_size_error() {
    // x30 is 31 heap objects that expand into a tree of 2^31 nodes.
    let mut heap = Heap::new();
    let mut x = Value::Int(0);
    for _ in 0..30 {
        x = Value::Heap(heap.alloc(HeapObject::Tuple(smallvec![x, x])).unwrap());
    }
    let started = std::time::Instant::now();
    let err = serialize(x, &heap).unwrap_err();
    assert!(err.contains("max_message_bytes"), "{err}");
    assert!(
        started.elapsed() < std::time::Duration::from_millis(100),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn test_million_element_list_round_trips() {
    on_small_stack(|| {
        let mut heap = Heap::new();
        let mut list = Value::Heap(
            heap.alloc(HeapObject::Data {
                tag: TAG_NIL,
                fields: smallvec![],
            })
            .unwrap(),
        );
        for i in 0..1_000_000 {
            list = Value::Heap(
                heap.alloc(HeapObject::Data {
                    tag: TAG_CONS,
                    fields: smallvec![Value::Int(i), list],
                })
                .unwrap(),
            );
        }
        let sendable = serialize(list, &heap).unwrap();
        assert!(matches!(&sendable, SendableValue::List(items) if items.len() == 1_000_000));
        let mut new_heap = Heap::new();
        deserialize(&sendable, &mut new_heap).unwrap();
        assert_eq!(new_heap.live_count(), 1_000_001);
    });
}

#[test]
fn test_deeply_nested_value_round_trips_without_recursion() {
    on_small_stack(|| {
        let mut heap = Heap::new();
        let value = nested_data(&mut heap, MAX_MESSAGE_DEPTH);
        let sendable = serialize(value, &heap).unwrap();
        assert_eq!(sendable.estimated_bytes(), 8);
        let copy = sendable.clone();
        let mut new_heap = Heap::new();
        deserialize(&sendable, &mut new_heap).unwrap();
        assert_eq!(new_heap.live_count(), MAX_MESSAGE_DEPTH);
        drop(copy);
    });
}

#[test]
fn test_value_nested_too_deep_is_rejected() {
    on_small_stack(|| {
        let mut heap = Heap::new();
        let value = nested_data(&mut heap, MAX_MESSAGE_DEPTH + 1);
        let err = serialize(value, &heap).unwrap_err();
        assert!(err.contains("nested deeper than"), "{err}");
    });
}

#[test]
fn test_strings_and_bytes_are_shared_not_copied() {
    let text: Arc<str> = Arc::from("x".repeat(1 << 20));
    let bytes: Arc<[u8]> = Arc::from(vec![7u8; 1 << 20]);
    let value = SendableValue::Tuple(vec![
        SendableValue::String(text.clone()),
        SendableValue::List(vec![SendableValue::Bytes(bytes.clone())]),
    ]);
    let copy = value.clone();
    match &copy {
        SendableValue::Tuple(fields) => {
            assert!(matches!(&fields[0], SendableValue::String(s) if Arc::ptr_eq(s, &text)));
            assert!(matches!(
                &fields[1],
                SendableValue::List(items)
                    if matches!(&items[0], SendableValue::Bytes(b) if Arc::ptr_eq(b, &bytes))
            ));
        }
        other => panic!("expected Tuple, got {other:?}"),
    }
}

fn int_list(heap: &mut Heap, len: i64) -> Value {
    let mut list = Value::Heap(
        heap.alloc(HeapObject::Data {
            tag: TAG_NIL,
            fields: smallvec![],
        })
        .unwrap(),
    );
    for i in (0..len).rev() {
        list = Value::Heap(
            heap.alloc(HeapObject::Data {
                tag: TAG_CONS,
                fields: smallvec![Value::Int(i), list],
            })
            .unwrap(),
        );
    }
    list
}

#[test]
fn test_serialize_shared_reuses_a_value_sent_before() {
    let mut heap = Heap::new();
    let list = int_list(&mut heap, 100);
    let (first, fresh) = serialize_shared(list, &mut heap).unwrap();
    assert!(fresh);
    let (second, fresh) = serialize_shared(list, &mut heap).unwrap();
    assert!(!fresh);
    assert!(Arc::ptr_eq(&first, &second));
    assert!(matches!(&*second, SendableValue::List(items) if items.len() == 100));
}

/// A collection frees slots that new objects then reuse, so a cached
/// serialization must not outlive it.
#[test]
fn test_serialize_shared_does_not_reuse_a_freed_slot() {
    let mut heap = Heap::new();
    let old = heap.alloc(HeapObject::String("old".into())).unwrap();
    serialize_shared(Value::Heap(old), &mut heap).unwrap();
    heap.collect(std::iter::empty());
    let new = heap.alloc(HeapObject::String("new".into())).unwrap();
    assert_eq!(new, old, "the test needs the freed slot to be reused");
    let (sent, fresh) = serialize_shared(Value::Heap(new), &mut heap).unwrap();
    assert!(fresh);
    assert!(matches!(&*sent, SendableValue::String(s) if &**s == "new"));
}

/// A cached value was checked against the limit in force when it was
/// cached; lowering the limit must check it again.
#[test]
fn test_serialize_shared_rechecks_a_lowered_message_limit() {
    let mut heap = Heap::new();
    let list = int_list(&mut heap, 1_000);
    serialize_shared(list, &mut heap).unwrap();
    heap.set_max_message_bytes(1_024);
    let err = serialize_shared(list, &mut heap).unwrap_err();
    assert!(err.contains("max_message_bytes"), "{err}");
}

/// `MakeRecClosures` rewrites a closure's captures after creating it.
#[test]
fn test_serialize_shared_sees_rewritten_closure_captures() {
    let mut heap = Heap::new();
    let closure = heap
        .alloc(HeapObject::Closure {
            proto_idx: 0,
            captures: Arc::from([Value::Int(1)]),
        })
        .unwrap();
    serialize_shared(Value::Heap(closure), &mut heap).unwrap();
    heap.set_closure_captures(closure, Arc::from([Value::Int(2)]))
        .unwrap();
    let (sent, _) = serialize_shared(Value::Heap(closure), &mut heap).unwrap();
    assert!(matches!(
        &*sent,
        SendableValue::Closure { captures, .. } if matches!(captures[..], [SendableValue::Int(2)])
    ));
}

/// Strings and bytes cross a process boundary by sharing their payload:
/// the receiving heap holds the same allocation as the sending one.
#[test]
fn test_round_trip_shares_string_and_byte_payloads() {
    let mut heap = Heap::new();
    let text: Arc<str> = Arc::from("x".repeat(1 << 16));
    let bytes: Arc<[u8]> = Arc::from(vec![7u8; 1 << 16]);
    let s = heap.alloc(HeapObject::String(text.clone())).unwrap();
    let b = heap.alloc(HeapObject::Bytes(bytes.clone())).unwrap();
    let pair = heap
        .alloc(HeapObject::Tuple(smallvec![Value::Heap(s), Value::Heap(b)]))
        .unwrap();

    let sendable = serialize(Value::Heap(pair), &heap).unwrap();
    let mut child = Heap::new();
    let Value::Heap(copy) = deserialize(&sendable, &mut child).unwrap() else {
        panic!("expected a heap value");
    };
    let HeapObject::Tuple(fields) = child.get(copy).unwrap() else {
        panic!("expected a tuple");
    };
    let (Value::Heap(s2), Value::Heap(b2)) = (fields[0], fields[1]) else {
        panic!("expected heap fields");
    };
    assert!(matches!(child.get(s2).unwrap(), HeapObject::String(t) if Arc::ptr_eq(t, &text)));
    assert!(matches!(child.get(b2).unwrap(), HeapObject::Bytes(t) if Arc::ptr_eq(t, &bytes)));
}
