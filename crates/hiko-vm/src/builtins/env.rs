use super::*;

pub(crate) fn entries() -> &'static [(&'static str, BuiltinFn)] {
    &[("getenv", getenv as BuiltinFn)]
}

pub(super) fn getenv(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let name = match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::String(s) => s.to_string(),
            _ => return Err("getenv: expected String".into()),
        },
        _ => return Err("getenv: expected String".into()),
    };
    // The value is not echoed: environment variables can hold secrets.
    match std::env::var(&name) {
        Ok(val) => heap_alloc(heap, HeapObject::String(val.into())),
        Err(std::env::VarError::NotPresent) => {
            heap_alloc(heap, HeapObject::String(String::new().into()))
        }
        Err(std::env::VarError::NotUnicode(_)) => {
            Err(format!("getenv: value of '{name}' is not valid Unicode"))
        }
    }
}
