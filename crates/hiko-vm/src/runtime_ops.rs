//! Shared process operation logic used by both single-threaded and multi-threaded runtimes.

mod join_group;
pub use join_group::GroupAdmission;
pub(crate) use join_group::{GroupInbox, JoinGroup};

use std::sync::Arc;

use smallvec::smallvec;

use crate::process::{AwaitKind, ChildOutcome, FiberJoinError, Pid, ProcessFailure};
use crate::sendable::{SendableValue, deserialize};
use crate::value::{Fields, HeapObject, Value};
use crate::vm::VM;

/// Deliver a child's result to a waiting parent.
pub fn deliver_result_to_parent(
    parent_vm: &mut VM,
    sendable: SendableValue,
) -> Result<(), ProcessFailure> {
    pop_await_placeholder(parent_vm, "deliver result")?;
    let val = deserialize_with_heap_limit(&sendable, &mut parent_vm.heap)?;
    parent_vm.push_value(val);
    Ok(())
}

fn pop_await_placeholder(parent_vm: &mut VM, what: &str) -> Result<(), ProcessFailure> {
    parent_vm
        .stack
        .pop()
        .map(|_| ())
        .ok_or_else(|| ProcessFailure::runtime(format!("{what}: stack underflow")))
}

use hiko_builtin_meta::{
    PROCESS_AWAIT_RESULT_ERR_TAG, PROCESS_AWAIT_RESULT_OK_TAG,
    PROCESS_JOIN_ERROR_ALREADY_JOINED_TAG, PROCESS_JOIN_ERROR_CANCELLED_TAG,
    PROCESS_JOIN_ERROR_FUEL_EXHAUSTED_TAG, PROCESS_JOIN_ERROR_HEAP_LIMIT_TAG,
    PROCESS_JOIN_ERROR_RUNTIME_ERROR_TAG,
};

pub fn deliver_join_result_to_parent(
    parent_vm: &mut VM,
    result: Result<SendableValue, FiberJoinError>,
) -> Result<(), ProcessFailure> {
    pop_await_placeholder(parent_vm, "deliver join result")?;
    let wrapped = match result {
        Ok(sendable) => {
            let value = deserialize_with_heap_limit(&sendable, &mut parent_vm.heap)?;
            alloc_data_value(
                &mut parent_vm.heap,
                PROCESS_AWAIT_RESULT_OK_TAG,
                smallvec![value],
            )?
        }
        Err(error) => {
            let error_value = encode_join_error(&mut parent_vm.heap, error)?;
            alloc_data_value(
                &mut parent_vm.heap,
                PROCESS_AWAIT_RESULT_ERR_TAG,
                smallvec![error_value],
            )?
        }
    };
    parent_vm.push_value(wrapped);
    Ok(())
}

/// Deliver a runtime-managed pid result to a waiting parent.
pub fn deliver_pid_to_parent(parent_vm: &mut VM, pid: Pid) -> Result<(), ProcessFailure> {
    pop_await_placeholder(parent_vm, "deliver pid")?;
    parent_vm.push_value(Value::Pid(pid.0));
    Ok(())
}

/// Create a child VM that inherits capabilities from the parent VM.
///
/// Process creation currently has four distinct stages:
///
/// 1. `VM::create_child()` shares the program, builtin table and capability
///    configuration with the parent.
/// 2. Spawn captures are deserialized into the child heap. Captures are
///    shared (`Arc`), because the parent sends one serialization of a value
///    to every child that captures it.
/// 3. `VM::setup_closure_call()` installs the initial frame for the closure.
/// 4. The runtime wraps the VM in `Process` and inserts it into its table.
///
/// Only stages 1-3 happen here. Table insertion remains runtime-specific.
pub fn create_child_vm_from_parent(
    parent_vm: &VM,
    proto_idx: usize,
    captures: Vec<Arc<SendableValue>>,
) -> Result<VM, ProcessFailure> {
    let live_process_slot = parent_vm.admit_child().map_err(ProcessFailure::runtime)?;
    let mut child_vm = parent_vm.create_child();
    child_vm.set_live_process_slot(live_process_slot);
    let child_captures: Vec<Value> = captures
        .iter()
        .map(|v| deserialize_with_heap_limit(v, &mut child_vm.heap))
        .collect::<Result<_, _>>()?;
    child_vm.setup_closure_call(proto_idx, &child_captures);
    Ok(child_vm)
}

fn encode_join_error(
    heap: &mut crate::heap::Heap,
    error: FiberJoinError,
) -> Result<Value, ProcessFailure> {
    match error {
        FiberJoinError::RuntimeError(message) => {
            let message_value = alloc_string_value(heap, message)?;
            alloc_data_value(
                heap,
                PROCESS_JOIN_ERROR_RUNTIME_ERROR_TAG,
                smallvec![message_value],
            )
        }
        FiberJoinError::Cancelled => {
            alloc_data_value(heap, PROCESS_JOIN_ERROR_CANCELLED_TAG, smallvec![])
        }
        FiberJoinError::FuelExhausted => {
            alloc_data_value(heap, PROCESS_JOIN_ERROR_FUEL_EXHAUSTED_TAG, smallvec![])
        }
        FiberJoinError::AlreadyJoined => {
            alloc_data_value(heap, PROCESS_JOIN_ERROR_ALREADY_JOINED_TAG, smallvec![])
        }
        FiberJoinError::HeapObjectLimitExceeded { live, limit } => {
            let count = |n| {
                i64::try_from(n).map(Value::Int).map_err(|_| {
                    ProcessFailure::RuntimeError("fiber heap count exceeds Natural".into())
                })
            };
            let pair = alloc_tuple_value(heap, smallvec![count(live)?, count(limit)?])?;
            alloc_data_value(heap, PROCESS_JOIN_ERROR_HEAP_LIMIT_TAG, smallvec![pair])
        }
    }
}

fn alloc_string_value(heap: &mut crate::heap::Heap, text: String) -> Result<Value, ProcessFailure> {
    alloc_heap_value(heap, HeapObject::String(text.into()))
}

fn alloc_tuple_value(
    heap: &mut crate::heap::Heap,
    fields: Fields,
) -> Result<Value, ProcessFailure> {
    alloc_heap_value(heap, HeapObject::Tuple(fields))
}

fn alloc_data_value(
    heap: &mut crate::heap::Heap,
    tag: u16,
    fields: Fields,
) -> Result<Value, ProcessFailure> {
    alloc_heap_value(heap, HeapObject::Data { tag, fields })
}

fn alloc_heap_value(
    heap: &mut crate::heap::Heap,
    object: HeapObject,
) -> Result<Value, ProcessFailure> {
    heap.alloc(object).map(Value::Heap).map_err(|e| match e {
        crate::heap::HeapLimitExceeded::NativeAdmissionRequired => {
            ProcessFailure::runtime(e.to_string())
        }
        crate::heap::HeapLimitExceeded::Objects { limit, live } => {
            ProcessFailure::HeapObjectLimitExceeded { limit, live }
        }
        crate::heap::HeapLimitExceeded::Bytes { .. }
        | crate::heap::HeapLimitExceeded::HostResources { .. } => {
            ProcessFailure::runtime(e.to_string())
        }
    })
}

fn deserialize_with_heap_limit(
    sendable: &SendableValue,
    heap: &mut crate::heap::Heap,
) -> Result<Value, ProcessFailure> {
    heap.charge_host_work(
        crate::sendable::SENDABLE_BOUNDARY_BASE_HOST_WORK
            .saturating_add(crate::sendable::host_work_for_sendable(sendable)),
    )
    .map_err(ProcessFailure::runtime)?;
    deserialize(sendable, heap).map_err(|e| match e {
        crate::heap::HeapLimitExceeded::NativeAdmissionRequired => {
            ProcessFailure::runtime(e.to_string())
        }
        crate::heap::HeapLimitExceeded::Objects { limit, live } => {
            ProcessFailure::HeapObjectLimitExceeded { limit, live }
        }
        crate::heap::HeapLimitExceeded::Bytes { .. }
        | crate::heap::HeapLimitExceeded::HostResources { .. } => {
            ProcessFailure::runtime(e.to_string())
        }
    })
}

/// How a pid relates to a parent process that the runtime currently owns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChildState {
    /// A child of the parent that has not terminated.
    Live,
    /// A terminated child of the parent whose result is still unconsumed.
    Terminated,
    /// An allocated pid with no process and no result left: a child whose
    /// result was consumed, or a child reaped with its parent. Await reports
    /// `AlreadyJoined`, cancel is a no-op, and wait_any treats it as complete.
    Reaped,
    /// A live or unconsumed process that belongs to another parent.
    NotChild,
    /// A pid that was never allocated.
    Unknown,
}

/// Deliver a child's terminal outcome to its parent according to the await
/// kind. A raw await of a failed child fails the parent.
pub(crate) fn deliver_await_outcome(
    parent_vm: &mut VM,
    await_kind: AwaitKind,
    outcome: ChildOutcome,
) -> Result<(), ProcessFailure> {
    match (await_kind, outcome) {
        (AwaitKind::Raw, ChildOutcome::Ok(sendable)) => {
            deliver_result_to_parent(parent_vm, sendable)
        }
        (AwaitKind::Raw, ChildOutcome::Err(failure)) => {
            Err(ProcessFailure::ChildProcessFailed(Box::new(failure)))
        }
        (AwaitKind::Result, ChildOutcome::Ok(sendable)) => {
            deliver_join_result_to_parent(parent_vm, Ok(sendable))
        }
        (AwaitKind::Result, ChildOutcome::Err(failure)) => deliver_join_result_to_parent(
            parent_vm,
            Err(FiberJoinError::from_process_failure(failure)),
        ),
    }
}

/// Answer an await on a child whose result was already consumed.
pub(crate) fn deliver_already_joined(
    parent_vm: &mut VM,
    await_kind: AwaitKind,
) -> Result<(), ProcessFailure> {
    match await_kind {
        AwaitKind::Raw => Err(ProcessFailure::runtime(
            "await: child result already consumed",
        )),
        AwaitKind::Result => {
            deliver_join_result_to_parent(parent_vm, Err(FiberJoinError::AlreadyJoined))
        }
    }
}

/// Deduplicate a pid list, preserving order.
pub fn dedup_pids(child_pids: Vec<Pid>) -> Vec<Pid> {
    let mut seen = std::collections::HashSet::with_capacity(child_pids.len());
    let mut unique = Vec::with_capacity(child_pids.len());
    for pid in child_pids {
        if seen.insert(pid) {
            unique.push(pid);
        }
    }
    unique
}

#[cfg(test)]
mod tests {
    use super::*;
    use hiko_compile::compiler::Compiler;
    use hiko_syntax::{lexer::Lexer, parser::Parser};

    fn test_vm() -> VM {
        let tokens = Lexer::new("val x = 0", 0).tokenize().expect("lex");
        let program = Parser::new(tokens).parse_program().expect("parse");
        let (compiled, _) = Compiler::compile(program).expect("compile");
        VM::try_new(compiled).expect("vm")
    }

    #[test]
    fn deliver_result_rejects_missing_placeholder() {
        let mut vm = test_vm();
        let err = deliver_result_to_parent(&mut vm, SendableValue::Int(42)).unwrap_err();
        assert_eq!(
            err,
            ProcessFailure::RuntimeError("deliver result: stack underflow".into())
        );
        assert!(vm.stack.is_empty());
    }

    #[test]
    fn deliver_join_result_rejects_missing_placeholder() {
        let mut vm = test_vm();
        let err = deliver_join_result_to_parent(&mut vm, Ok(SendableValue::Int(42))).unwrap_err();
        assert_eq!(
            err,
            ProcessFailure::RuntimeError("deliver join result: stack underflow".into())
        );
        assert!(vm.stack.is_empty());
    }

    #[test]
    fn deliver_pid_rejects_missing_placeholder() {
        let mut vm = test_vm();
        let err = deliver_pid_to_parent(&mut vm, Pid(42)).unwrap_err();
        assert_eq!(
            err,
            ProcessFailure::RuntimeError("deliver pid: stack underflow".into())
        );
        assert!(vm.stack.is_empty());
    }

    #[test]
    fn deliver_result_replaces_placeholder() {
        let mut vm = test_vm();
        vm.stack.push(Value::Unit);
        deliver_result_to_parent(&mut vm, SendableValue::Int(42)).expect("deliver");
        assert!(matches!(vm.stack.as_slice(), [Value::Int(42)]));
    }

    #[test]
    fn deliver_pid_replaces_placeholder() {
        let mut vm = test_vm();
        vm.stack.push(Value::Unit);
        deliver_pid_to_parent(&mut vm, Pid(42)).expect("deliver pid");
        assert!(matches!(vm.stack.as_slice(), [Value::Pid(42)]));
    }
}
