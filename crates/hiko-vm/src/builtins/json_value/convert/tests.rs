use super::*;
use crate::builtins::json_decode::decoder_child::isolated;

// A fresh heap cannot collect in heap_alloc. After the operation the returned
// root alone must retain every list cell, pair, string and constructor.
fn read_back(heap: &mut Heap, root: Value) {
    let Value::Heap(r) = root else {
        panic!("expected constructor")
    };
    heap.collect(std::iter::once(r));
    let get = |value| {
        let Value::Heap(r) = value else {
            panic!("expected heap ref")
        };
        heap.get(r).unwrap()
    };
    let mut node = root;
    for _ in 0..127 {
        let HeapObject::Data {
            tag: TAG_JOBJECT,
            fields,
        } = get(node)
        else {
            panic!("object")
        };
        let HeapObject::Data {
            tag: crate::vm::TAG_CONS,
            fields,
        } = get(fields[0])
        else {
            panic!("list")
        };
        let HeapObject::Tuple(pair) = get(fields[0]) else {
            panic!("pair")
        };
        assert!(matches!(get(pair[0]), HeapObject::String(s) if &**s == "x"));
        node = pair[1];
    }
    assert!(
        matches!(get(node), HeapObject::Data { tag: TAG_JINT, fields } if matches!(fields[..], [Value::Int(7)]))
    );
}

#[test]
fn depth_conversion_cleanup_and_readback() {
    isolated("conversion", || {
        let mut dom = Json::from(7);
        for _ in 0..127 {
            dom = Json::Object(serde_json::Map::from_iter([("x".into(), dom)]));
        }
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(256 * 1024)
                .spawn_scoped(scope, || {
                    // 1 leaf and key, pair, nil, cons, object per level. Refuse
                    // the final constructor, not the initial capacity check.
                    let limit = 5 * 127;
                    #[cfg(feature = "builtin-json")]
                    {
                        let mut heap = Heap::new();
                        let root = json_to_hiko(&dom, &mut heap).unwrap();
                        read_back(&mut heap, root);
                        let mut limited = Heap::new();
                        limited.set_max_objects(limit);
                        let error = json_to_hiko(&dom, &mut limited).unwrap_err();
                        assert!(error.contains("heap limit exceeded"));
                        assert_eq!(limited.live_count(), limit);
                        limited.collect(std::iter::empty());
                        assert_eq!(limited.live_count(), 0);
                    }
                    #[cfg(feature = "builtin-http")]
                    {
                        use crate::io_backend::IoResult;
                        use crate::sendable::deserialize;
                        let completion = || IoResult::Ok {
                            value: json_value_to_sendable(&dom).unwrap(),
                            io_bytes: 1,
                        };
                        drop(completion()); // abandoned before delivery
                        let mut heap = Heap::new();
                        let value = completion().deliver(&mut heap, None).unwrap();
                        let root = deserialize(&value, &mut heap).unwrap();
                        read_back(&mut heap, root);
                        let mut limited = Heap::new();
                        limited.set_max_objects(limit);
                        assert!(deserialize(&value, &mut limited).is_err());
                        assert_eq!(limited.live_count(), limit);
                    }
                })
                .unwrap()
                .join()
                .unwrap();
        });
    });
}
