use super::*;
use std::sync::Arc;

// Host work in opcode-equivalents, from the host_work_calibration example
// (docs/builtins/accounting-matrix.md#calibration).
const BYTES_CHEAP_HOST_WORK: u64 = 5;
const BYTES_ALLOC_HOST_WORK: u64 = 10;
/// UTF-8 validation and copy.
const TO_STRING_PER_KIB_HOST_WORK: u64 = 42;
const TO_BYTES_PER_KIB_HOST_WORK: u64 = 8;
/// Per KiB of the slice copied.
const SLICE_PER_KIB_HOST_WORK: u64 = 10;

pub(crate) fn entries() -> &'static [(&'static str, BuiltinFn)] {
    &[
        ("bytes_length", bytes_length as BuiltinFn),
        ("bytes_to_string", bytes_to_string),
        ("string_to_bytes", string_to_bytes),
        ("bytes_get", bytes_get),
        ("bytes_slice", bytes_slice),
    ]
}

pub(super) fn bytes_length(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    charge(heap, "bytes_length", BYTES_CHEAP_HOST_WORK)?;
    match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::Bytes(b) => Ok(Value::Int(b.len() as i64)),
            _ => Err("bytes_length: expected Bytes".into()),
        },
        _ => Err("bytes_length: expected Bytes".into()),
    }
}

pub(super) fn bytes_to_string(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let byte_len = match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::Bytes(b) => b.len(),
            _ => return Err("bytes_to_string: expected Bytes".into()),
        },
        _ => return Err("bytes_to_string: expected Bytes".into()),
    };
    charge(
        heap,
        "bytes_to_string",
        host_work(BYTES_ALLOC_HOST_WORK, TO_STRING_PER_KIB_HOST_WORK, byte_len),
    )?;
    match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::Bytes(b) => {
                let text = std::str::from_utf8(b).map_err(|e| format!("bytes_to_string: {e}"))?;
                heap_alloc(heap, HeapObject::String(text.into()))
            }
            _ => Err("bytes_to_string: expected Bytes".into()),
        },
        _ => Err("bytes_to_string: expected Bytes".into()),
    }
}

pub(super) fn string_to_bytes(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let byte_len = match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::String(s) => s.len(),
            _ => return Err("string_to_bytes: expected String".into()),
        },
        _ => return Err("string_to_bytes: expected String".into()),
    };
    charge(
        heap,
        "string_to_bytes",
        host_work(BYTES_CHEAP_HOST_WORK, TO_BYTES_PER_KIB_HOST_WORK, byte_len),
    )?;
    match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::String(s) => heap_alloc(heap, HeapObject::Bytes(s.as_bytes().into())),
            _ => Err("string_to_bytes: expected String".into()),
        },
        _ => Err("string_to_bytes: expected String".into()),
    }
}

pub(super) fn bytes_get(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    charge(heap, "bytes_get", BYTES_CHEAP_HOST_WORK)?;
    let (v0, v1) = match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::Tuple(t) if t.len() >= 2 => (t[0], t[1]),
            _ => return Err("bytes_get: expected (Bytes, Int)".into()),
        },
        _ => return Err("bytes_get: expected (Bytes, Int)".into()),
    };
    let bytes = match v0 {
        Value::Heap(r) => match heap.get(r).map_err(|e| e.to_string())? {
            HeapObject::Bytes(b) => b,
            _ => return Err("bytes_get: expected Bytes".into()),
        },
        _ => return Err("bytes_get: expected Bytes".into()),
    };
    let idx = match v1 {
        Value::Int(n) if n >= 0 => n as usize,
        Value::Int(n) => return Err(format!("bytes_get: index must be non-negative, got {n}")),
        _ => return Err("bytes_get: expected Int for index".into()),
    };
    if idx >= bytes.len() {
        return Err(format!(
            "bytes_get: index {} out of bounds (length {})",
            idx,
            bytes.len()
        ));
    }
    Ok(Value::Int(bytes[idx] as i64))
}

pub(super) fn bytes_slice(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    charge(heap, "bytes_slice", BYTES_ALLOC_HOST_WORK)?;
    let (v0, v1, v2) = match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::Tuple(t) if t.len() >= 3 => (t[0], t[1], t[2]),
            _ => return Err("bytes_slice: expected (Bytes, Int, Int)".into()),
        },
        _ => return Err("bytes_slice: expected (Bytes, Int, Int)".into()),
    };
    let bytes = match v0 {
        Value::Heap(r) => match heap.get(r).map_err(|e| e.to_string())? {
            HeapObject::Bytes(b) => b.clone(),
            _ => return Err("bytes_slice: expected Bytes".into()),
        },
        _ => return Err("bytes_slice: expected Bytes".into()),
    };
    let start = match v1 {
        Value::Int(n) if n >= 0 => n as usize,
        Value::Int(n) => return Err(format!("bytes_slice: start must be non-negative, got {n}")),
        _ => return Err("bytes_slice: expected Int for start".into()),
    };
    let len = match v2 {
        Value::Int(n) if n >= 0 => n as usize,
        Value::Int(n) => return Err(format!("bytes_slice: length must be non-negative, got {n}")),
        _ => return Err("bytes_slice: expected Int for length".into()),
    };
    let end = (start + len).min(bytes.len());
    let start = start.min(bytes.len());
    charge(
        heap,
        "bytes_slice",
        host_work(0, SLICE_PER_KIB_HOST_WORK, end - start),
    )?;
    heap_alloc(heap, HeapObject::Bytes(Arc::from(&bytes[start..end])))
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::*;
    use super::*;

    fn bytes_arg(heap: &mut Heap, data: &[u8]) -> Value {
        heap_alloc(heap, HeapObject::Bytes(data.into())).unwrap()
    }

    fn heap_bytes(value: Value, heap: &Heap) -> Vec<u8> {
        match value {
            Value::Heap(r) => match heap.get(r).unwrap() {
                HeapObject::Bytes(b) => b.to_vec(),
                other => panic!("expected bytes, got {other:?}"),
            },
            other => panic!("expected heap bytes, got {other:?}"),
        }
    }

    #[test]
    fn bytes_length_nonempty() {
        let mut heap = Heap::new();
        let arg = bytes_arg(&mut heap, &[1, 2, 3, 4, 5]);
        let result = bytes_length(&[arg], &mut heap).unwrap();
        assert_int(result, 5);
    }

    #[test]
    fn bytes_length_empty() {
        let mut heap = Heap::new();
        let arg = bytes_arg(&mut heap, &[]);
        let result = bytes_length(&[arg], &mut heap).unwrap();
        assert_int(result, 0);
    }

    #[test]
    fn bytes_length_type_error() {
        let mut heap = Heap::new();
        let result = bytes_length(&[Value::Int(0)], &mut heap);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("expected Bytes"));
    }

    #[test]
    fn bytes_length_respects_host_work_limit() {
        let mut heap = Heap::new();
        heap.set_max_host_work(BYTES_CHEAP_HOST_WORK - 1);
        let arg = bytes_arg(&mut heap, &[1, 2, 3]);
        let result = bytes_length(&[arg], &mut heap);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("host work budget exceeded"));
    }

    #[test]
    fn bytes_to_string_valid_utf8() {
        let mut heap = Heap::new();
        let arg = bytes_arg(&mut heap, b"hello");
        let result = bytes_to_string(&[arg], &mut heap).unwrap();
        assert_eq!(heap_string(result, &heap), "hello");
    }

    #[test]
    fn bytes_to_string_rejects_invalid_utf8() {
        let mut heap = Heap::new();
        let arg = bytes_arg(&mut heap, &[0x66, 0xFF]);
        let err = bytes_to_string(&[arg], &mut heap).unwrap_err();
        assert_eq!(
            err,
            "bytes_to_string: invalid utf-8 sequence of 1 bytes from index 1"
        );
    }

    #[test]
    fn bytes_to_string_multibyte_utf8() {
        let mut heap = Heap::new();
        let arg = bytes_arg(&mut heap, "é👨‍👩‍👧".as_bytes());
        let result = bytes_to_string(&[arg], &mut heap).unwrap();
        assert_eq!(heap_string(result, &heap), "é👨‍👩‍👧");
    }

    #[test]
    fn bytes_to_string_empty() {
        let mut heap = Heap::new();
        let arg = bytes_arg(&mut heap, &[]);
        let result = bytes_to_string(&[arg], &mut heap).unwrap();
        assert_eq!(heap_string(result, &heap), "");
    }

    #[test]
    fn string_to_bytes_ascii() {
        let mut heap = Heap::new();
        let arg = string_arg(&mut heap, "abc");
        let result = string_to_bytes(&[arg], &mut heap).unwrap();
        assert_eq!(heap_bytes(result, &heap), b"abc");
    }

    #[test]
    fn string_to_bytes_unicode() {
        let mut heap = Heap::new();
        let arg = string_arg(&mut heap, "é");
        let result = string_to_bytes(&[arg], &mut heap).unwrap();
        assert_eq!(heap_bytes(result, &heap), "é".as_bytes());
    }

    #[test]
    fn string_to_bytes_empty() {
        let mut heap = Heap::new();
        let arg = string_arg(&mut heap, "");
        let result = string_to_bytes(&[arg], &mut heap).unwrap();
        assert_eq!(heap_bytes(result, &heap), Vec::<u8>::new());
    }

    #[test]
    fn bytes_get_first() {
        let mut heap = Heap::new();
        let b = bytes_arg(&mut heap, &[10, 20, 30]);
        let arg = tuple2(&mut heap, b, Value::Int(0));
        let result = bytes_get(&[arg], &mut heap).unwrap();
        assert_int(result, 10);
    }

    #[test]
    fn bytes_get_last() {
        let mut heap = Heap::new();
        let b = bytes_arg(&mut heap, &[10, 20, 30]);
        let arg = tuple2(&mut heap, b, Value::Int(2));
        let result = bytes_get(&[arg], &mut heap).unwrap();
        assert_int(result, 30);
    }

    #[test]
    fn bytes_get_out_of_bounds() {
        let mut heap = Heap::new();
        let b = bytes_arg(&mut heap, &[10, 20]);
        let arg = tuple2(&mut heap, b, Value::Int(5));
        let result = bytes_get(&[arg], &mut heap);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("out of bounds"));
    }

    #[test]
    fn bytes_get_negative_index() {
        let mut heap = Heap::new();
        let b = bytes_arg(&mut heap, &[10, 20]);
        let arg = tuple2(&mut heap, b, Value::Int(-1));
        let result = bytes_get(&[arg], &mut heap);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("non-negative"));
    }

    #[test]
    fn bytes_slice_basic() {
        let mut heap = Heap::new();
        let b = bytes_arg(&mut heap, &[1, 2, 3, 4, 5]);
        let arg = tuple3(&mut heap, b, Value::Int(1), Value::Int(3));
        let result = bytes_slice(&[arg], &mut heap).unwrap();
        assert_eq!(heap_bytes(result, &heap), vec![2, 3, 4]);
    }

    #[test]
    fn bytes_slice_whole() {
        let mut heap = Heap::new();
        let b = bytes_arg(&mut heap, &[1, 2, 3]);
        let arg = tuple3(&mut heap, b, Value::Int(0), Value::Int(3));
        let result = bytes_slice(&[arg], &mut heap).unwrap();
        assert_eq!(heap_bytes(result, &heap), vec![1, 2, 3]);
    }

    #[test]
    fn bytes_slice_past_end_clamped() {
        let mut heap = Heap::new();
        let b = bytes_arg(&mut heap, &[1, 2, 3]);
        // start=1, len=100 => clamped to end
        let arg = tuple3(&mut heap, b, Value::Int(1), Value::Int(100));
        let result = bytes_slice(&[arg], &mut heap).unwrap();
        assert_eq!(heap_bytes(result, &heap), vec![2, 3]);
    }

    #[test]
    fn bytes_slice_empty() {
        let mut heap = Heap::new();
        let b = bytes_arg(&mut heap, &[1, 2, 3]);
        let arg = tuple3(&mut heap, b, Value::Int(1), Value::Int(0));
        let result = bytes_slice(&[arg], &mut heap).unwrap();
        assert_eq!(heap_bytes(result, &heap), Vec::<u8>::new());
    }

    #[test]
    fn bytes_slice_negative_start() {
        let mut heap = Heap::new();
        let b = bytes_arg(&mut heap, &[1, 2, 3]);
        let arg = tuple3(&mut heap, b, Value::Int(-1), Value::Int(2));
        let result = bytes_slice(&[arg], &mut heap);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("non-negative"));
    }
}
