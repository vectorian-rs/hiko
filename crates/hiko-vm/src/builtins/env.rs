use super::*;
use crate::outcome;
use hiko_builtin_meta::EnvError;

pub(crate) fn entries() -> &'static [(&'static str, BuiltinFn)] {
    &[("getenv", getenv as BuiltinFn)]
}

pub(super) fn getenv(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let name = match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::String(s) => s.as_ref(),
            _ => return Err("getenv: expected String".into()),
        },
        _ => return Err("getenv: expected String".into()),
    };
    // The value is not echoed: environment variables can hold secrets.
    if name.is_empty() || name.contains(['=', '\0']) {
        return outcome::alloc(heap, Err(EnvError::InvalidName));
    }
    let value = match std::env::var(name) {
        Ok(value) => Some(heap_alloc(heap, HeapObject::String(value.into()))?),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            return outcome::alloc(heap, Err(EnvError::InvalidUnicode));
        }
    };
    let optional = outcome::option(heap, value)?;
    outcome::alloc(heap, Ok::<_, EnvError>(optional))
}
