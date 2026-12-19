use super::*;
use hiko_builtin_meta::TimeError;
use std::sync::OnceLock;

pub(crate) fn entries() -> &'static [(&'static str, BuiltinFn)] {
    &[
        ("epoch", epoch as BuiltinFn),
        ("epoch_ms", epoch_ms),
        ("monotonic_ms", monotonic_ms),
        ("sleep", sleep),
    ]
}

pub(super) fn epoch(_args: &[Value], _heap: &mut Heap) -> Result<Value, String> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| format!("epoch: {e}"))?
        .as_secs();
    Ok(Value::Int(secs as i64))
}

pub(super) fn epoch_ms(_args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    clock(
        heap,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok(),
    )
}

pub(crate) fn clock(
    heap: &mut Heap,
    elapsed: Option<std::time::Duration>,
) -> Result<Value, String> {
    let result = elapsed.ok_or(TimeError::ClockUnavailable).and_then(|d| {
        i64::try_from(d.as_millis())
            .map(Value::Int)
            .map_err(|_| TimeError::Overflow)
    });
    crate::outcome::alloc(heap, result)
}

static MONO_ORIGIN: OnceLock<std::time::Instant> = OnceLock::new();

pub(super) fn monotonic_ms(_args: &[Value], _heap: &mut Heap) -> Result<Value, String> {
    let origin = MONO_ORIGIN.get_or_init(std::time::Instant::now);
    Ok(Value::Int(origin.elapsed().as_millis() as i64))
}

pub(super) fn sleep(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let [Value::Int(ms)] = args else {
        return Err("sleep: expected Int".into());
    };
    let result = match u64::try_from(*ms) {
        Err(_) => return Err("sleep: invalid Natural duration".into()),
        Ok(ms) => crate::io_backend::blocking_sleep(std::time::Duration::from_millis(ms))
            .map(|()| Value::Unit),
    };
    crate::outcome::alloc(heap, result)
}
