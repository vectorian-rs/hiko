use super::*;
use {
    crate::value::{HeapObject, Value},
    smallvec::smallvec,
};

/// `Result.Ok value` or `Result.Err error`, built in `heap`. Running out of
/// heap stops the script; it never becomes an `Err`.
pub(crate) fn alloc<E: NativeError>(
    heap: &mut crate::heap::Heap,
    outcome: Result<Value, E>,
) -> Result<Value, String> {
    alloc_with(outcome, |object| crate::builtins::heap_alloc(heap, object))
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

#[cfg(any(
    feature = "builtin-env",
    feature = "builtin-dict",
    feature = "builtin-json",
    feature = "builtin-bytes",
    feature = "builtin-stdio"
))]
pub(crate) fn option(heap: &mut crate::heap::Heap, value: Option<Value>) -> Result<Value, String> {
    crate::builtins::heap_alloc(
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
        AbiScalar::Enum(tag) => install(HeapObject::Data {
            tag,
            fields: smallvec![],
        }),
        AbiScalar::Int(n) => Ok(Value::Int(n)),
        AbiScalar::OffsetEnum { offset, tag } => {
            let variant = install(HeapObject::Data {
                tag,
                fields: smallvec![],
            })?;
            install(HeapObject::Tuple(smallvec![Value::Int(offset), variant]))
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
