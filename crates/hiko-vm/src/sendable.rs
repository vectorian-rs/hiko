//! SendableValue: the process boundary type.
//!
//! Only SendableValue may cross process boundaries.
//! It contains no GcRef and no continuations. A closure is sent as its
//! function index and its captures, which is enough because every process
//! runs the same compiled program.
//!
//! Every walk over a value here (serialize, deserialize, size estimate, clone
//! and drop) uses an explicit work stack rather than recursion, so a deeply
//! nested value cannot overflow the Rust stack. Serialization also counts the
//! size of what it produces, so a small heap value with heavy sharing (a DAG
//! that expands into an exponentially large tree) fails fast with an error.

use std::collections::HashMap;
use std::sync::Arc;

use crate::heap::{Heap, HeapLimitExceeded};
use crate::value::{Fields, GcRef, HeapObject, Value};
use crate::vm::{TAG_CONS, TAG_NIL};

pub const SENDABLE_BOUNDARY_BASE_HOST_WORK: u64 = 10;
const SENDABLE_HOST_WORK_PER_KIB: u64 = 1;

/// Default for `max_message_bytes`: the largest serialized value one spawn
/// capture, child result or similar transfer may produce.
pub const DEFAULT_MAX_MESSAGE_BYTES: u64 = 64 * 1024 * 1024;

/// Deepest nesting a serialized value may have. Lists count as one level,
/// however long they are.
pub const MAX_MESSAGE_DEPTH: usize = 100_000;

/// Bytes counted against `max_message_bytes` for each node, on top of the
/// payload of strings and bytes. This is the in-memory size of one node.
pub(crate) const MESSAGE_NODE_BYTES: u64 = std::mem::size_of::<SendableValue>() as u64;

pub fn host_work_for_sendable(value: &SendableValue) -> u64 {
    let (bytes, nodes) = value.payload_and_dict_nodes();
    (bytes as u64)
        .div_ceil(1024)
        .saturating_mul(SENDABLE_HOST_WORK_PER_KIB)
        .saturating_add(nodes)
}

/// Private alternating key/value sequence. Only an ordered VM walk can build it.
#[cfg(feature = "builtin-dict")]
#[derive(Debug)]
pub struct DictSnapshot(Vec<SendableValue>);

/// A value that can cross process boundaries without local heap references.
#[derive(Debug)]
pub enum SendableValue {
    Int(i64),
    Word(u64),
    Pid(u64),
    Float(f64),
    Bool(bool),
    Char(char),
    Unit,
    String(Arc<str>),
    Bytes(Arc<[u8]>),
    #[cfg(feature = "builtin-dict")]
    Dict(DictSnapshot),
    Tuple(Vec<SendableValue>),
    List(Vec<SendableValue>),
    Data {
        tag: u16,
        fields: Vec<SendableValue>,
    },
    Closure {
        proto_idx: usize,
        captures: Vec<SendableValue>,
    },
    /// Index into the builtin table, which is the same in every process.
    Builtin(u16),
}

/// How to rebuild a container from its already-converted children.
enum Shape {
    #[cfg(feature = "builtin-dict")]
    Dict,
    Tuple,
    List,
    Data(u16),
    Closure(usize),
}

impl SendableValue {
    fn children(&self) -> &[SendableValue] {
        match self {
            #[cfg(feature = "builtin-dict")]
            SendableValue::Dict(snapshot) => &snapshot.0,
            SendableValue::Tuple(fields)
            | SendableValue::List(fields)
            | SendableValue::Data { fields, .. }
            | SendableValue::Closure {
                captures: fields, ..
            } => fields,
            _ => &[],
        }
    }

    fn children_mut(&mut self) -> Option<&mut Vec<SendableValue>> {
        match self {
            #[cfg(feature = "builtin-dict")]
            SendableValue::Dict(snapshot) => Some(&mut snapshot.0),
            SendableValue::Tuple(fields)
            | SendableValue::List(fields)
            | SendableValue::Data { fields, .. }
            | SendableValue::Closure {
                captures: fields, ..
            } => Some(fields),
            _ => None,
        }
    }

    fn container(shape: Shape, fields: Vec<SendableValue>) -> Self {
        match shape {
            #[cfg(feature = "builtin-dict")]
            Shape::Dict => SendableValue::Dict(DictSnapshot(fields)),
            Shape::Tuple => SendableValue::Tuple(fields),
            Shape::List => SendableValue::List(fields),
            Shape::Data(tag) => SendableValue::Data { tag, fields },
            Shape::Closure(proto_idx) => SendableValue::Closure {
                proto_idx,
                captures: fields,
            },
        }
    }

    /// Payload bytes of this node alone, not counting children.
    fn own_bytes(&self) -> usize {
        match self {
            #[cfg(feature = "builtin-dict")]
            SendableValue::Dict(_) => 0,
            SendableValue::Int(_)
            | SendableValue::Word(_)
            | SendableValue::Pid(_)
            | SendableValue::Float(_) => 8,
            SendableValue::Bool(_) => 1,
            SendableValue::Builtin(_) => 2,
            SendableValue::Char(_) => 4,
            SendableValue::Unit => 0,
            SendableValue::String(text) => text.len(),
            SendableValue::Bytes(bytes) => bytes.len(),
            SendableValue::Tuple(_)
            | SendableValue::List(_)
            | SendableValue::Data { .. }
            | SendableValue::Closure { .. } => 0,
        }
    }

    /// Approximate payload bytes represented by this value.
    pub fn estimated_bytes(&self) -> usize {
        self.payload_and_dict_nodes().0
    }

    fn payload_and_dict_nodes(&self) -> (usize, u64) {
        let mut total = 0usize;
        #[cfg(feature = "builtin-dict")]
        let mut nodes = 0u64;
        #[cfg(not(feature = "builtin-dict"))]
        let nodes = 0u64;
        let mut stack = vec![self];
        while let Some(value) = stack.pop() {
            total = total.saturating_add(value.own_bytes());
            #[cfg(feature = "builtin-dict")]
            if let Self::Dict(snapshot) = value {
                nodes = nodes.saturating_add((snapshot.0.len() / 2).max(1) as u64);
            }
            stack.extend(value.children());
        }
        (total, nodes)
    }

    /// Host memory this value occupies: its nodes plus the payload of its
    /// strings and bytes. This is what `max_message_bytes` limits.
    fn footprint(&self) -> usize {
        let mut total = 0usize;
        let mut stack = vec![self];
        while let Some(value) = stack.pop() {
            total = total
                .saturating_add(MESSAGE_NODE_BYTES as usize)
                .saturating_add(value.own_bytes());
            stack.extend(value.children());
        }
        total
    }

    /// Checked group-retention size, paying before each visited node. One
    /// bounded traversal accounts for scalars, containers and shared leaves.
    pub(crate) fn checked_footprint(&self, heap: &mut Heap) -> Result<u64, String> {
        let mut total = 0u64;
        let mut stack = vec![self];
        while let Some(value) = stack.pop() {
            heap.charge_host_work(1)?;
            total = total
                .checked_add(MESSAGE_NODE_BYTES)
                .and_then(|n| n.checked_add(value.own_bytes() as u64))
                .ok_or_else(|| "fiber_await_all: footprint overflow".to_string())?;
            stack
                .try_reserve(value.children().len())
                .map_err(|e| format!("fiber_await_all: footprint allocation: {e}"))?;
            stack.extend(value.children());
        }
        Ok(total)
    }

    /// Copy a leaf. Strings, bytes and host configs share their `Arc`.
    fn clone_leaf(&self) -> Self {
        match self {
            #[cfg(feature = "builtin-dict")]
            SendableValue::Dict(_) => unreachable!("dictionary is a container"),
            SendableValue::Int(n) => SendableValue::Int(*n),
            SendableValue::Word(w) => SendableValue::Word(*w),
            SendableValue::Pid(pid) => SendableValue::Pid(*pid),
            SendableValue::Float(f) => SendableValue::Float(*f),
            SendableValue::Bool(b) => SendableValue::Bool(*b),
            SendableValue::Char(c) => SendableValue::Char(*c),
            SendableValue::Unit => SendableValue::Unit,
            SendableValue::Builtin(idx) => SendableValue::Builtin(*idx),
            SendableValue::String(s) => SendableValue::String(s.clone()),
            SendableValue::Bytes(b) => SendableValue::Bytes(b.clone()),
            SendableValue::Tuple(_)
            | SendableValue::List(_)
            | SendableValue::Data { .. }
            | SendableValue::Closure { .. } => {
                unreachable!("clone_leaf called on a container")
            }
        }
    }

    fn shape(&self) -> Option<Shape> {
        match self {
            #[cfg(feature = "builtin-dict")]
            SendableValue::Dict(_) => Some(Shape::Dict),
            SendableValue::Tuple(_) => Some(Shape::Tuple),
            SendableValue::List(_) => Some(Shape::List),
            SendableValue::Data { tag, .. } => Some(Shape::Data(*tag)),
            SendableValue::Closure { proto_idx, .. } => Some(Shape::Closure(*proto_idx)),
            _ => None,
        }
    }
}

/// Pop the last `count` values off `out`, in order.
fn take_last<T>(out: &mut Vec<T>, count: usize) -> Vec<T> {
    out.split_off(out.len() - count)
}

impl Clone for SendableValue {
    fn clone(&self) -> Self {
        enum Task<'a> {
            Visit(&'a SendableValue),
            Build(Shape, usize),
        }
        let mut tasks = vec![Task::Visit(self)];
        let mut out = Vec::new();
        while let Some(task) = tasks.pop() {
            match task {
                Task::Visit(value) => match value.shape() {
                    Some(shape) => {
                        let children = value.children();
                        tasks.push(Task::Build(shape, children.len()));
                        tasks.extend(children.iter().rev().map(Task::Visit));
                    }
                    None => out.push(value.clone_leaf()),
                },
                Task::Build(shape, count) => {
                    let fields = take_last(&mut out, count);
                    out.push(SendableValue::container(shape, fields));
                }
            }
        }
        out.pop().expect("clone produces one value")
    }
}

impl Drop for SendableValue {
    fn drop(&mut self) {
        // Move nested children onto a heap-allocated stack so that dropping a
        // deep value does not recurse once per level.
        let Some(fields) = self.children_mut() else {
            return;
        };
        if fields.iter().all(|field| field.children().is_empty()) {
            return;
        }
        let mut stack = std::mem::take(fields);
        while let Some(mut value) = stack.pop() {
            if let Some(fields) = value.children_mut() {
                stack.append(fields);
            }
        }
    }
}

/// Bytes counted against `max_message_bytes` for a scalar leaf.
fn scalar_message_bytes(value: Value) -> u64 {
    let payload = match value {
        Value::Int(_) | Value::Word(_) | Value::Pid(_) | Value::Float(_) => 8,
        Value::Bool(_) => 1,
        Value::Builtin(_) => 2,
        Value::Char(_) => 4,
        Value::Unit | Value::Heap(_) => 0,
    };
    MESSAGE_NODE_BYTES + payload
}

/// The heap children of an object as `serialize` will visit them: a list is
/// one node whose children are its elements.
fn message_children(r: GcRef, heap: &Heap) -> Result<Vec<Value>, String> {
    match heap.get(r).map_err(|e| e.to_string())? {
        HeapObject::String(_) | HeapObject::Bytes(_) => Ok(Vec::new()),
        #[cfg(feature = "builtin-dict")]
        HeapObject::Dict(root) => {
            // Only the first two children are wire fields. Links are
            // flattened when measuring depth and expanded snapshot size.
            let mut fields = Vec::with_capacity(4);
            if let Some(n) = root.0 {
                fields.push(Value::Heap(n.key));
                fields.push(n.value);
                fields.extend(n.left.into_iter().chain(n.right).map(Value::Heap));
            }
            Ok(fields)
        }
        HeapObject::Tuple(fields) => Ok(fields.to_vec()),
        HeapObject::Data { tag, fields } if is_list(*tag, fields) => list_items(r, heap),
        HeapObject::Data { fields, .. } => Ok(fields.to_vec()),
        HeapObject::Closure { captures, .. } => Ok(captures.to_vec()),
        HeapObject::Rng { .. } => Err("cannot send Rng state across processes".into()),
        HeapObject::HostHandle { .. } => {
            Err("cannot send host resource handles across processes".into())
        }
    }
}

/// Check, before building anything, that serializing `value` stays within
/// `max_bytes` and [`MAX_MESSAGE_DEPTH`].
///
/// Each distinct heap object is measured once and memoized, so this takes
/// time proportional to the heap objects reachable from `value`, even when
/// sharing makes the serialized tree exponentially larger.
fn check_message_size(value: Value, heap: &Heap, max_bytes: u64) -> Result<u64, String> {
    let Value::Heap(root) = value else {
        return Ok(0);
    };
    // Serialized size, depth and expanded dictionary work of each measured object.
    let mut measured: HashMap<GcRef, (u64, usize, u64)> = HashMap::new();
    // (object, its children once they have been pushed for measuring)
    let mut stack: Vec<(GcRef, Option<Vec<Value>>)> = vec![(root, None)];
    while let Some((r, pushed)) = stack.pop() {
        if measured.contains_key(&r) {
            continue;
        }
        let Some(children) = pushed else {
            let children = message_children(r, heap)?;
            let unmeasured: Vec<_> = children
                .iter()
                .filter_map(|child| match child {
                    Value::Heap(c) if !measured.contains_key(c) => Some((*c, None)),
                    _ => None,
                })
                .collect();
            stack.push((r, Some(children)));
            stack.extend(unmeasured);
            continue;
        };
        let object = heap.get(r)?;
        let payload = match object {
            HeapObject::String(s) => s.len() as u64,
            HeapObject::Bytes(b) => b.len() as u64,
            _ => 0,
        };
        let mut bytes = MESSAGE_NODE_BYTES.saturating_add(payload);
        let mut depth = 0;
        #[cfg(feature = "builtin-dict")]
        let dict = matches!(object, HeapObject::Dict(_));
        #[cfg(not(feature = "builtin-dict"))]
        let dict = false;
        let mut work = u64::from(dict);
        for (index, child) in children.into_iter().enumerate() {
            let (child_bytes, child_depth, child_work) = match child {
                Value::Heap(c) => measured[&c],
                scalar => (scalar_message_bytes(scalar), 0, 0),
            };
            work = work.saturating_add(child_work);
            if dict && index >= 2 {
                bytes = bytes.saturating_add(child_bytes - MESSAGE_NODE_BYTES);
                depth = depth.max(child_depth);
                continue;
            }
            bytes = bytes.saturating_add(child_bytes);
            depth = depth.max(child_depth + 1);
        }
        if bytes > max_bytes {
            return Err(format!(
                "value exceeds max_message_bytes ({max_bytes} bytes)"
            ));
        }
        if depth > MAX_MESSAGE_DEPTH {
            return Err(format!(
                "value is nested deeper than {MAX_MESSAGE_DEPTH} levels"
            ));
        }
        measured.insert(r, (bytes, depth, work));
    }
    Ok(measured[&root].2)
}

/// Serialize a VM Value into a SendableValue.
/// Returns Err if the value contains non-sendable types
/// (continuations, Rng, provider handles), is larger than the
/// heap's `max_message_bytes`, or is nested deeper than [`MAX_MESSAGE_DEPTH`].
pub fn serialize(value: Value, heap: &Heap) -> Result<SendableValue, String> {
    check_message_size(value, heap, heap.max_message_bytes())?;
    materialize(value, heap)
}

/// The outer error is terminal even for a global the child never reads.
/// The inner error (for example a captured RNG) may be cached until use.
pub(crate) fn prepare_transfer(
    value: Value,
    heap: &mut Heap,
) -> Result<Result<SendableValue, String>, String> {
    let work = match check_message_size(value, heap, heap.max_message_bytes()) {
        Ok(work) => work,
        Err(error) => return Ok(Err(error)),
    };
    if work > 0 {
        heap.charge_host_work(work)?;
    }
    Ok(materialize(value, heap))
}

fn materialize(value: Value, heap: &Heap) -> Result<SendableValue, String> {
    enum Task {
        Visit(Value),
        Build(Shape, usize),
    }
    let mut tasks = vec![Task::Visit(value)];
    let mut out = Vec::new();
    while let Some(task) = tasks.pop() {
        let r = match task {
            Task::Build(shape, count) => {
                let fields = take_last(&mut out, count);
                out.push(SendableValue::container(shape, fields));
                continue;
            }
            Task::Visit(Value::Heap(r)) => r,
            Task::Visit(scalar) => {
                out.push(serialize_scalar(scalar)?);
                continue;
            }
        };
        match heap.get(r).map_err(|e| e.to_string())? {
            HeapObject::String(s) => out.push(SendableValue::String(s.clone())),
            HeapObject::Bytes(b) => out.push(SendableValue::Bytes(b.clone())),
            HeapObject::Data { tag, fields } if is_list(*tag, fields) => {
                let items = list_items(r, heap)?;
                tasks.push(Task::Build(Shape::List, items.len()));
                tasks.extend(items.into_iter().rev().map(Task::Visit));
            }
            #[cfg(feature = "builtin-dict")]
            HeapObject::Dict(root) => {
                let count = root
                    .0
                    .map_or(0, |n| n.size as usize)
                    .checked_mul(2)
                    .ok_or("dictionary snapshot too large")?;
                tasks
                    .try_reserve(
                        count
                            .checked_add(1)
                            .ok_or("dictionary snapshot too large")?,
                    )
                    .map_err(|e| format!("dictionary snapshot: {e}"))?;
                tasks.push(Task::Build(Shape::Dict, count));
                // Only AVL links recurse (height bounded by the u32 count).
                // Values, including nested dictionaries, stay on the task stack.
                fn push_reverse(
                    heap: &Heap,
                    r: GcRef,
                    tasks: &mut Vec<Task>,
                ) -> Result<(), String> {
                    let HeapObject::Dict(root) = heap.get(r)? else {
                        return Err("invalid dictionary link".into());
                    };
                    if let Some(n) = root.0 {
                        if let Some(right) = n.right {
                            push_reverse(heap, right, tasks)?;
                        }
                        tasks.push(Task::Visit(n.value));
                        tasks.push(Task::Visit(Value::Heap(n.key)));
                        if let Some(left) = n.left {
                            push_reverse(heap, left, tasks)?;
                        }
                    }
                    Ok(())
                }
                push_reverse(heap, r, &mut tasks)?;
            }
            HeapObject::Tuple(fields) => {
                tasks.push(Task::Build(Shape::Tuple, fields.len()));
                tasks.extend(fields.iter().rev().copied().map(Task::Visit));
            }
            HeapObject::Data { tag, fields } => {
                tasks.push(Task::Build(Shape::Data(*tag), fields.len()));
                tasks.extend(fields.iter().rev().copied().map(Task::Visit));
            }
            HeapObject::Closure {
                proto_idx,
                captures,
            } => {
                tasks.push(Task::Build(Shape::Closure(*proto_idx), captures.len()));
                tasks.extend(captures.iter().rev().copied().map(Task::Visit));
            }
            _ => return Err(message_children(r, heap).unwrap_err()),
        }
    }
    Ok(out.pop().expect("serialize produces one value"))
}

/// Serialize a value for several recipients, such as a spawn capture that
/// many children share.
///
/// The serialized form of a heap value is cached in `heap` (see
/// [`Heap::remember_sent`]), so sending the same value again costs one
/// lookup instead of a walk over the value. Returns the value and whether
/// it was serialized now rather than found in the cache.
pub fn serialize_shared(
    value: Value,
    heap: &mut Heap,
) -> Result<(Arc<SendableValue>, bool), String> {
    let Value::Heap(r) = value else {
        return Ok((Arc::new(serialize_scalar(value)?), true));
    };
    if let Some(sent) = heap.sent(r) {
        return Ok((sent, false));
    }
    let sendable = Arc::new(prepare_transfer(value, heap)??);
    heap.remember_sent(r, sendable.clone(), sendable.footprint());
    Ok((sendable, true))
}

fn serialize_scalar(value: Value) -> Result<SendableValue, String> {
    match value {
        Value::Int(n) => Ok(SendableValue::Int(n)),
        Value::Word(w) => Ok(SendableValue::Word(w)),
        Value::Pid(pid) => Ok(SendableValue::Pid(pid)),
        Value::Float(f) => Ok(SendableValue::Float(f)),
        Value::Bool(b) => Ok(SendableValue::Bool(b)),
        Value::Char(c) => Ok(SendableValue::Char(c)),
        Value::Unit => Ok(SendableValue::Unit),
        Value::Builtin(idx) => Ok(SendableValue::Builtin(idx)),
        Value::Heap(_) => unreachable!("serialize_scalar called on a heap value"),
    }
}

fn is_list(tag: u16, fields: &Fields) -> bool {
    (tag == TAG_NIL && fields.is_empty()) || (tag == TAG_CONS && fields.len() == 2)
}

/// The elements of a cons-list, which is sent as one flat `List` node.
fn list_items(head: GcRef, heap: &Heap) -> Result<Vec<Value>, String> {
    let mut items = Vec::new();
    let mut cur = Value::Heap(head);
    loop {
        match cur {
            Value::Heap(r) => match heap.get(r).map_err(|e| e.to_string())? {
                HeapObject::Data { tag, fields } if *tag == TAG_NIL && fields.is_empty() => {
                    return Ok(items);
                }
                HeapObject::Data { tag, fields } if *tag == TAG_CONS && fields.len() == 2 => {
                    items.push(fields[0]);
                    cur = fields[1];
                }
                _ => return Err("malformed list during serialization".into()),
            },
            _ => return Err("malformed list during serialization".into()),
        }
    }
}

/// Deserialize a SendableValue into a VM Value, allocating into the given heap.
///
/// `msg` is only read, so one value shared by several recipients (a
/// snapshot global, a cached spawn capture) is never copied before it is
/// rebuilt in each recipient's heap.
pub fn deserialize(msg: &SendableValue, heap: &mut Heap) -> Result<Value, HeapLimitExceeded> {
    enum Task<'a> {
        Visit(&'a SendableValue),
        Build(Shape, usize),
    }
    let mut tasks = vec![Task::Visit(msg)];
    let mut out: Vec<Value> = Vec::new();
    while let Some(task) = tasks.pop() {
        match task {
            Task::Visit(value) => match value.shape() {
                Some(shape) => {
                    let children = value.children();
                    tasks.push(Task::Build(shape, children.len()));
                    tasks.extend(children.iter().rev().map(Task::Visit));
                }
                None => out.push(deserialize_leaf(value, heap)?),
            },
            #[cfg(feature = "builtin-dict")]
            Task::Build(Shape::Dict, count) => {
                let start = out.len() - count;
                let root = rebuild_dict(&out[start..], heap)?;
                out.truncate(start);
                out.push(Value::Heap(root));
            }
            Task::Build(Shape::List, count) => {
                let items = take_last(&mut out, count);
                let mut list = Value::Heap(heap.alloc(HeapObject::Data {
                    tag: TAG_NIL,
                    fields: Fields::new(),
                })?);
                for item in items.into_iter().rev() {
                    list = Value::Heap(heap.alloc(HeapObject::Data {
                        tag: TAG_CONS,
                        fields: Fields::from_slice(&[item, list]),
                    })?);
                }
                out.push(list);
            }
            Task::Build(Shape::Tuple, count) => {
                let fields = Fields::from_vec(take_last(&mut out, count));
                out.push(Value::Heap(heap.alloc(HeapObject::Tuple(fields))?));
            }
            Task::Build(Shape::Data(tag), count) => {
                let fields = Fields::from_vec(take_last(&mut out, count));
                out.push(Value::Heap(heap.alloc(HeapObject::Data { tag, fields })?));
            }
            Task::Build(Shape::Closure(proto_idx), count) => {
                let captures = take_last(&mut out, count);
                out.push(Value::Heap(heap.alloc(HeapObject::Closure {
                    proto_idx,
                    captures: captures.into(),
                })?));
            }
        }
    }
    Ok(out.pop().expect("deserialize produces one value"))
}

#[cfg(feature = "builtin-dict")]
fn rebuild_dict(fields: &[Value], heap: &mut Heap) -> Result<GcRef, HeapLimitExceeded> {
    use crate::value::DictRoot;
    if fields.is_empty() {
        return heap.alloc(HeapObject::Dict(DictRoot(None)));
    }
    // DictSnapshot has a private constructor. Its keys were checked by
    // insertion and cannot be changed by a recipient. Only tree height
    // consumes Rust stack, not nesting of values.
    let size = (fields.len() / 2) as u32;
    let mid = (size as usize / 2) * 2;
    let Value::Heap(key) = fields[mid] else {
        unreachable!("private snapshot key")
    };
    let left = if mid == 0 {
        None
    } else {
        Some(rebuild_dict(&fields[..mid], heap)?)
    };
    let right = if mid + 2 == fields.len() {
        None
    } else {
        Some(rebuild_dict(&fields[mid + 2..], heap)?)
    };
    let height = (u32::BITS - size.leading_zeros()) as u8;
    heap.alloc(HeapObject::Dict(DictRoot(Some(hiko_dict::Node {
        key,
        value: fields[mid + 1],
        left,
        right,
        height,
        size,
    }))))
}

fn deserialize_leaf(value: &SendableValue, heap: &mut Heap) -> Result<Value, HeapLimitExceeded> {
    match value {
        SendableValue::Int(n) => Ok(Value::Int(*n)),
        SendableValue::Word(w) => Ok(Value::Word(*w)),
        SendableValue::Pid(pid) => Ok(Value::Pid(*pid)),
        SendableValue::Float(f) => Ok(Value::Float(*f)),
        SendableValue::Bool(b) => Ok(Value::Bool(*b)),
        SendableValue::Char(c) => Ok(Value::Char(*c)),
        SendableValue::Unit => Ok(Value::Unit),
        SendableValue::Builtin(idx) => Ok(Value::Builtin(*idx)),
        SendableValue::String(s) => Ok(Value::Heap(heap.alloc(HeapObject::String(s.clone()))?)),
        SendableValue::Bytes(b) => Ok(Value::Heap(heap.alloc(HeapObject::Bytes(b.clone()))?)),
        #[cfg(feature = "builtin-dict")]
        SendableValue::Dict(_) => unreachable!("dictionary is a container"),
        SendableValue::Tuple(_)
        | SendableValue::List(_)
        | SendableValue::Data { .. }
        | SendableValue::Closure { .. } => {
            unreachable!("deserialize_leaf called on a container")
        }
    }
}

#[cfg(test)]
mod tests;
