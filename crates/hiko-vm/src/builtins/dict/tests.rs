use super::*;
use crate::sendable::{MESSAGE_NODE_BYTES, deserialize, serialize, serialize_shared};

fn key(heap: &mut Heap, s: &str) -> GcRef {
    heap.alloc(HeapObject::String(s.into())).unwrap()
}
fn add(heap: &mut Heap, root: Option<GcRef>, k: GcRef, v: Value) -> GcRef {
    hiko_dict::insert(&mut Storage(heap), root, k, v).unwrap()
}
fn entries(heap: &mut Heap, root: GcRef) -> Vec<(String, Value)> {
    let mut result = vec![];
    hiko_dict::visit(&mut Storage(heap), Some(root), false, &mut |s, k, v| {
        result.push((text(s.0, k)?.to_owned(), v));
        Ok(())
    })
    .unwrap();
    result
}

#[test]
fn exact_keys_and_retained_versions_survive_gc() {
    let mut heap = Heap::new();
    let keys = ["", "a", "a\0", "e\u{301}", "é", "🦀"];
    let mut root = None;
    for s in keys.iter().rev() {
        let k = key(&mut heap, s);
        root = Some(add(&mut heap, root, k, Value::Heap(k)));
    }
    let old = root.unwrap();
    let k = key(&mut heap, "a");
    let changed = add(&mut heap, root, k, Value::Int(42));
    let removed = hiko_dict::remove(&mut Storage(&mut heap), Some(changed), k)
        .unwrap()
        .unwrap();
    heap.collect([old, changed, removed].into_iter());
    let original = entries(&mut heap, old);
    assert_eq!(
        original.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(),
        keys
    );
    for (s, v) in original {
        assert_eq!(text(&heap, arg(&[v]).unwrap()).unwrap(), s)
    }
    assert!(matches!(entries(&mut heap, changed)[1].1, Value::Int(42)));
    assert_eq!(entries(&mut heap, removed)[1].0, "a\0");
    heap.collect([old].into_iter());
    assert_eq!(heap.live_count(), keys.len() * 2);
}

#[test]
fn point_and_conversion_limits_are_terminal() {
    for by_work in [true, false] {
        let mut h = Heap::new();
        let prefix = "x".repeat(4096);
        let a = key(&mut h, &prefix);
        let b = key(&mut h, &format!("{prefix}x"));
        let root = add(&mut h, None, a, Value::Unit);
        let before = h.live_count();
        if by_work {
            h.set_max_host_work(h.host_work_used() + 3)
        } else {
            h.set_max_bytes(h.live_bytes() + size_of::<HeapObject>())
        }
        let error =
            hiko_dict::insert(&mut Storage(&mut h), Some(root), b, Value::Unit).unwrap_err();
        assert!(
            error.contains(if by_work { "host work" } else { "memory" }),
            "{error}"
        );
        h.collect([root].into_iter());
        assert_eq!(h.live_count(), before - 1);
        if !by_work {
            h.set_max_bytes(h.live_bytes() + size_of::<HeapObject>());
        }
        assert!(to_list(&[Value::Heap(root)], &mut h).is_err());
    }
}

#[test]
fn transfer_counts_expansion_rejects_forbidden_values_and_rebuilds_after_gc() {
    let mut h = Heap::new();
    let k = key(&mut h, "k");
    let z = key(&mut h, "z");
    let leaf = add(&mut h, None, k, Value::Unit);
    let first = add(&mut h, None, k, Value::Heap(leaf));
    let tree = add(&mut h, Some(first), z, Value::Heap(leaf));
    // Root + twice (outer key + inner dict + inner key + unit).
    let bytes = 9 * MESSAGE_NODE_BYTES + 4;
    h.set_max_message_bytes(bytes - 1);
    assert!(serialize_shared(Value::Heap(tree), &mut h).is_err());
    h.set_max_message_bytes(bytes);
    let (snapshot, fresh) = serialize_shared(Value::Heap(tree), &mut h).unwrap();
    assert!(fresh);
    assert!(!serialize_shared(Value::Heap(tree), &mut h).unwrap().1);
    let mut receiver = Heap::new();
    receiver.set_max_objects(1);
    assert!(deserialize(&snapshot, &mut receiver).is_err());
    receiver.collect(std::iter::empty());
    assert_eq!(receiver.live_count(), 0);
    let mut receiver = Heap::new();
    let result = deserialize(&(*snapshot).clone(), &mut receiver).unwrap();
    let root = arg(&[result]).unwrap();
    receiver.collect([root].into_iter());
    let fields = entries(&mut receiver, root);
    assert_eq!(fields.len(), 2);
    for (_, v) in fields {
        assert_eq!(entries(&mut receiver, arg(&[v]).unwrap())[0].0, "k");
    }
    let rng = h.alloc(HeapObject::Rng { state: 1, inc: 1 }).unwrap();
    let bad = add(&mut h, None, k, Value::Heap(rng));
    assert!(serialize(Value::Heap(bad), &h).unwrap_err().contains("Rng"));
    h.set_max_message_bytes(bytes);
    h.set_max_host_work(h.host_work_used() + 3);
    assert!(
        serialize_shared(Value::Heap(tree), &mut h)
            .unwrap_err()
            .contains("host work")
    );
}

#[test]
fn nested_dict_depth_is_logical_not_tree_height() {
    use crate::sendable::MAX_MESSAGE_DEPTH;
    let mut heap = Heap::new();
    let k = key(&mut heap, "k");
    let mut child = Value::Unit;
    for _ in 0..MAX_MESSAGE_DEPTH {
        child = Value::Heap(add(&mut heap, None, k, child));
    }
    let msg = serialize(child, &heap).unwrap();
    let copy = msg.clone();
    drop(msg);
    let mut recipient = Heap::new();
    deserialize(&copy, &mut recipient).unwrap();
    let too_deep = add(&mut heap, None, k, child);
    assert!(
        serialize(Value::Heap(too_deep), &heap)
            .unwrap_err()
            .contains("nested deeper")
    );
}

#[test]
fn dict_update_counters() {
    for n in [256, 1024, 4096] {
        let mut h = Heap::new();
        let mut root = None;
        let prefix = "x".repeat(256);
        for i in 0..n {
            let k = key(&mut h, &format!("{prefix}{i:04}"));
            root = Some(add(&mut h, root, k, Value::Int(i)));
        }
        let k = key(&mut h, &format!("{prefix}{n:04}"));
        let (bytes, objects, work) = (h.live_bytes(), h.live_count(), h.host_work_used());
        let next = add(&mut h, root, k, Value::Int(n));
        let copies = h.live_count() - objects;
        let charged = h.host_work_used() - work;
        // Every comparison has a fixed 260-byte upper bound here. Count the
        // search path independently from the metadata reads during rebalancing.
        let mut comparisons = 0;
        let mut path = root;
        while let Some(r) = path {
            comparisons += 1;
            path = Storage(&mut h).read(r).unwrap().right;
        }
        let reads = charged - copies as u64 - comparisons * 261;
        eprintln!(
            "n={n} reads={reads} copied={copies} comparison_byte_budget={} allocated_bytes={}",
            comparisons * 260,
            h.live_bytes() - bytes
        );
        assert!(copies <= 2 * comparisons as usize && reads <= 10 * comparisons);
        assert_eq!(Storage(&mut h).read(next).unwrap().size, n as u32 + 1);
    }
}
