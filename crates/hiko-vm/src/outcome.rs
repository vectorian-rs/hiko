//! Typed outcomes of native operations (#280).
//!
//! A fallible native has two channels. Its Rust `Err(String)` stops the
//! script: policy, quotas, limits, cancellation and failures nobody
//! classified. A handled failure is data: `Result.Err` around a native error
//! case. A native computes `Result<Result<T, E>, String>` and encodes the
//! inner result at its boundary: [`encode`] for an I/O worker, which has no
//! heap, and [`alloc`] for a builtin that runs in the VM.

use crate::sendable::SendableValue;
use hiko_builtin_meta::{AbiScalar, NativeError, RESULT_ERR_TAG, RESULT_OK_TAG};
use {
    crate::builtins::support::heap_alloc,
    crate::heap::Heap,
    crate::value::{HeapObject, Value},
    smallvec::smallvec,
};

/// `Result.Ok value` or `Result.Err error`, for the VM to build later.
pub(crate) fn encode<E: NativeError>(outcome: Result<SendableValue, E>) -> SendableValue {
    let (tag, field) = match outcome {
        Ok(value) => (RESULT_OK_TAG, value),
        Err(error) => {
            let (tag, payload) = error.into_parts();
            let fields = payload.map(sendable_scalar).into_iter().collect();
            (RESULT_ERR_TAG, SendableValue::Data { tag, fields })
        }
    };
    SendableValue::Data {
        tag,
        fields: vec![field],
    }
}

/// `Result.Ok value` or `Result.Err error`, built in `heap`. Running out of
/// heap stops the script; it never becomes an `Err`.
pub(crate) fn alloc<E: NativeError>(
    heap: &mut Heap,
    outcome: Result<Value, E>,
) -> Result<Value, String> {
    alloc_with(outcome, |object| heap_alloc(heap, object))
}

/// The reader reserves an entire result before installing any of its objects.
pub(crate) fn alloc_with<E: NativeError>(
    outcome: Result<Value, E>,
    mut install: impl FnMut(HeapObject) -> Result<Value, String>,
) -> Result<Value, String> {
    let (tag, field) = match outcome {
        Ok(value) => (RESULT_OK_TAG, value),
        Err(error) => {
            let (tag, payload) = error.into_parts();
            let fields = payload
                .map(|value| value_scalar(&mut install, value))
                .transpose()?
                .into_iter()
                .collect();
            (RESULT_ERR_TAG, install(HeapObject::Data { tag, fields })?)
        }
    };
    install(HeapObject::Data {
        tag,
        fields: smallvec![field],
    })
}

fn sendable_scalar(scalar: AbiScalar) -> SendableValue {
    match scalar {
        AbiScalar::Int(n) => SendableValue::Int(n),
        AbiScalar::ReaderSyntax { offset, reason } => SendableValue::Tuple(vec![
            SendableValue::Int(offset),
            SendableValue::Data {
                tag: reason,
                fields: vec![],
            },
        ]),
        AbiScalar::OptionalInt(n) => SendableValue::Data {
            tag: option_tag(n.is_some()),
            fields: n.map(SendableValue::Int).into_iter().collect(),
        },
        AbiScalar::IntRecord(values) => SendableValue::Tuple(values.map(SendableValue::Int).into()),
    }
}

fn option_tag(present: bool) -> u16 {
    if present {
        hiko_builtin_meta::OPTION_SOME_TAG
    } else {
        hiko_builtin_meta::OPTION_NONE_TAG
    }
}

pub(crate) fn option(heap: &mut Heap, value: Option<Value>) -> Result<Value, String> {
    heap_alloc(
        heap,
        HeapObject::Data {
            tag: option_tag(value.is_some()),
            fields: value.into_iter().collect(),
        },
    )
}

fn value_scalar(
    install: &mut impl FnMut(HeapObject) -> Result<Value, String>,
    scalar: AbiScalar,
) -> Result<Value, String> {
    match scalar {
        AbiScalar::Int(n) => Ok(Value::Int(n)),
        AbiScalar::ReaderSyntax { offset, reason } => {
            let reason = install(HeapObject::Data {
                tag: reason,
                fields: smallvec![],
            })?;
            install(HeapObject::Tuple(smallvec![Value::Int(offset), reason]))
        }
        AbiScalar::OptionalInt(n) => install(HeapObject::Data {
            tag: option_tag(n.is_some()),
            fields: n.map(Value::Int).into_iter().collect(),
        }),
        AbiScalar::IntRecord([a, b]) => {
            install(HeapObject::Tuple(smallvec![Value::Int(a), Value::Int(b)]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hiko_builtin_meta::FilesystemError;

    /// The two encodings agree: building the sendable form in a heap gives
    /// the same value as building it directly.
    #[test]
    fn encode_and_alloc_build_the_same_values() {
        for outcome in [
            Ok(7),
            Err(FilesystemError::NotFound),
            Err(FilesystemError::InvalidUtf8(3)),
        ] {
            let mut heap = Heap::new();
            let sent = encode(outcome.clone().map(SendableValue::Int));
            let via_sendable = crate::sendable::deserialize(&sent, &mut heap).unwrap();
            let direct = alloc(&mut heap, outcome.map(Value::Int)).unwrap();
            let shown = |value| format!("{:?}", crate::sendable::serialize(value, &heap));
            assert_eq!(shown(via_sendable), shown(direct));
        }
    }

    /// Building an outcome that does not fit stops the script on both
    /// boundaries: it never turns into a recoverable `Err`.
    #[test]
    fn a_full_heap_stops_instead_of_returning_err() {
        for outcome in [Ok(7), Err(FilesystemError::InvalidUtf8(3))] {
            let mut heap = Heap::new();
            heap.set_max_objects(0);
            assert!(alloc(&mut heap, outcome.clone().map(Value::Int)).is_err());
            let sent = encode(outcome.map(SendableValue::Int));
            assert!(crate::sendable::deserialize(&sent, &mut heap).is_err());
        }
        // Room for the error case but not the Result around it.
        let mut heap = Heap::new();
        heap.set_max_objects(1);
        assert!(alloc(&mut heap, Err::<Value, _>(FilesystemError::NotFound)).is_err());
    }

    /// Outcomes survive a collection once they are rooted, as a builtin's
    /// return value is.
    #[test]
    fn outcomes_survive_a_forced_collection() {
        let mut heap = Heap::new();
        let ok = alloc(&mut heap, Ok::<_, FilesystemError>(Value::Int(7))).unwrap();
        let err = alloc(&mut heap, Err::<Value, _>(FilesystemError::InvalidUtf8(3))).unwrap();
        let shown = |heap: &Heap, value| format!("{:?}", crate::sendable::serialize(value, heap));
        let before = (shown(&heap, ok), shown(&heap, err));
        let roots = [ok, err].into_iter().filter_map(|value| match value {
            Value::Heap(r) => Some(r),
            _ => None,
        });
        heap.collect(roots);
        assert_eq!((shown(&heap, ok), shown(&heap, err)), before);
    }

    #[test]
    fn err_wraps_the_case_tag_in_the_result_err_tag() {
        let sent = encode(Err::<SendableValue, _>(FilesystemError::InvalidUtf8(3)));
        let SendableValue::Data { tag, ref fields } = sent else {
            panic!("not data")
        };
        assert_eq!(tag, RESULT_ERR_TAG);
        let [SendableValue::Data { tag: 2, fields }] = fields.as_slice() else {
            panic!("not InvalidUtf8: {fields:?}")
        };
        assert!(matches!(fields.as_slice(), [SendableValue::Int(3)]));
    }
}
