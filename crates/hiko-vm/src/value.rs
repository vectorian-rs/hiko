use smallvec::SmallVec;
use std::fmt;
use std::mem::size_of;
use std::sync::Arc;

/// Inline storage for up to 2 Values (32 bytes) without heap allocation.
/// Covers cons cells (2 fields), pairs, and nullary/unary constructors.
/// Larger tuples spill to heap transparently.
pub type Fields = SmallVec<[Value; 2]>;

/// Index into the GC heap. Copy, 4 bytes, no Drop.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GcRef(pub(crate) u32);

/// Runtime value. Copy, no reference counting, no Drop.
/// Heap-allocated objects are referenced via GcRef indices.
#[derive(Clone, Copy, Debug)]
pub enum Value {
    Int(i64),
    Word(u64),
    Pid(u64),
    Float(f64),
    Bool(bool),
    Char(char),
    Unit,
    Heap(GcRef),
    Builtin(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HostHandleId(pub u64);

/// Runtime kind tag for an opaque host resource handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostHandleKind {
    /// A kind no builtin creates; tests use it.
    Unsupported,
    /// A kind an extension defines, by name. The name is also the key for
    /// its per-kind limit (`limits.host_resources`).
    Extension(&'static str),
    #[cfg(feature = "builtin-json-reader")]
    JsonReader,
}

/// VM-owned opaque native resource. Heap values store only a small typed handle;
/// the native Rust object is kept in the owning heap's host-resource table.
pub enum HostResource {
    /// A resource no builtin creates; tests use it.
    Unsupported,
    /// A native object owned by an extension, such as an SDK client.
    Extension {
        kind: &'static str,
        value: Arc<dyn std::any::Any + Send + Sync>,
    },
    /// One fallibly allocated owner; temporarily leased by VM dispatch, never GC.
    #[cfg(feature = "builtin-json-reader")]
    JsonReader(Vec<hiko_json::OwnedReader>),
}

impl std::fmt::Debug for HostResource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            #[cfg(feature = "builtin-json-reader")]
            HostResource::JsonReader(_) => f.write_str("JsonReader"),
            HostResource::Unsupported => f.write_str("Unsupported"),
            HostResource::Extension { kind, .. } => write!(f, "Extension({kind})"),
        }
    }
}

impl HostResource {
    pub fn kind(&self) -> HostHandleKind {
        match self {
            #[cfg(feature = "builtin-json-reader")]
            HostResource::JsonReader(_) => HostHandleKind::JsonReader,
            HostResource::Unsupported => HostHandleKind::Unsupported,
            HostResource::Extension { kind, .. } => HostHandleKind::Extension(kind),
        }
    }
}

/// Only VM code can construct dictionary nodes and their child links.
#[cfg(feature = "builtin-dict")]
#[derive(Debug)]
pub struct DictRoot(pub(crate) Option<hiko_dict::Node<GcRef, Value>>);

/// Heap-allocated objects managed by the GC.
#[derive(Debug)]
pub enum HeapObject {
    /// Immutable text. The payload is shared, not copied, when the string is
    /// sent to another process or read by a builtin.
    String(Arc<str>),
    Tuple(Fields),
    #[cfg(feature = "builtin-dict")]
    Dict(DictRoot),
    Data {
        tag: u16,
        fields: Fields,
    },
    Closure {
        proto_idx: usize,
        captures: Arc<[Value]>,
    },
    /// Immutable bytes, shared like `String`.
    Bytes(Arc<[u8]>),
    /// Opaque native host resource. The actual Rust object lives in the VM heap's host-resource table.
    HostHandle {
        kind: HostHandleKind,
        id: HostHandleId,
    },
    /// Opaque RNG state (PCG-XSH-RR-64/32).
    Rng {
        state: u64,
        inc: u64,
    },
}

/// One decoded `InstallHandler` clause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandlerClause {
    pub effect_tag: u16,
    pub action: ClauseAction,
}

/// What `Perform` does when a clause matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClauseAction {
    /// Call the closure in this absolute stack slot with the payload, at the
    /// perform site. Its result is the result of `perform`.
    Provide { closure_slot: usize },
    /// Unwind to the handler and run the clause body at this absolute
    /// instruction pointer in the handler's frame.
    Abort { ip: usize },
}

impl HeapObject {
    /// Approximate bytes retained by this heap object.
    ///
    /// This is a first-pass accounting model for VM memory limits. It counts
    /// the object storage itself plus directly owned dynamic buffers, but it
    /// deliberately does not attempt to de-duplicate shared `Arc` payloads:
    /// a string or byte payload counts in full against every heap that holds
    /// it.
    pub fn estimated_bytes(&self) -> usize {
        fn spilled_value_bytes(fields: &Fields) -> usize {
            if fields.spilled() {
                fields.capacity() * size_of::<Value>()
            } else {
                0
            }
        }

        let base = size_of::<HeapObject>();
        match self {
            HeapObject::HostHandle { .. } => {
                base + size_of::<HostHandleKind>() + size_of::<HostHandleId>()
            }
            HeapObject::String(s) => base + s.len(),
            HeapObject::Tuple(fields) => base + spilled_value_bytes(fields),
            HeapObject::Data { fields, .. } => base + spilled_value_bytes(fields),
            HeapObject::Closure { .. } => base,
            HeapObject::Bytes(bytes) => base + bytes.len(),
            HeapObject::Rng { .. } => base,
            #[cfg(feature = "builtin-dict")]
            HeapObject::Dict(_) => base,
        }
    }

    /// O(1) count of raw outgoing value slots, including scalar values.
    /// Used to prepay a scan before filtering it into GcRef edges.
    pub(crate) fn raw_gc_slots(&self) -> usize {
        match self {
            Self::Tuple(fields) | Self::Data { fields, .. } => fields.len(),
            Self::Closure { captures, .. } => captures.len(),
            #[cfg(feature = "builtin-dict")]
            Self::Dict(DictRoot(Some(_))) => 4,
            _ => 0,
        }
    }

    /// Visit all GcRefs directly contained in this object.
    pub fn for_each_gc_ref(&self, mut f: impl FnMut(GcRef)) {
        let visit = |values: &[Value], f: &mut dyn FnMut(GcRef)| {
            for v in values {
                if let Value::Heap(r) = v {
                    f(*r);
                }
            }
        };
        match self {
            HeapObject::HostHandle { .. } => {}
            HeapObject::String(_) | HeapObject::Bytes(_) | HeapObject::Rng { .. } => {}
            #[cfg(feature = "builtin-dict")]
            HeapObject::Dict(DictRoot(node)) => {
                if let Some(n) = node {
                    f(n.key);
                    if let Value::Heap(v) = n.value {
                        f(v);
                    }
                    if let Some(l) = n.left {
                        f(l);
                    }
                    if let Some(r) = n.right {
                        f(r);
                    }
                }
            }
            HeapObject::Tuple(elems) => visit(elems, &mut f),
            HeapObject::Data { fields, .. } => visit(fields, &mut f),
            HeapObject::Closure { captures, .. } => visit(captures, &mut f),
        }
    }
}

/// Builtin function entry, stored in a VM-level table.
#[derive(Clone)]
pub struct BuiltinEntry {
    pub name: Arc<str>,
    pub func: BuiltinFn,
}

pub type BuiltinFn = fn(&[Value], &mut crate::heap::Heap) -> Result<Value, String>;

impl Value {
    pub fn is_heap(&self) -> bool {
        matches!(self, Value::Heap(_))
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{n}"),
            Value::Word(w) => write!(f, "0w{w}"),
            Value::Pid(pid) => write!(f, "<pid {pid}>"),
            Value::Float(n) => write!(f, "{n}"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Char(c) => write!(f, "{c}"),
            Value::Unit => write!(f, "()"),
            Value::Heap(_) => write!(f, "<heap>"),
            Value::Builtin(id) => write!(f, "<builtin:{id}>"),
        }
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    fn value_and_heap_object_sizes() {
        assert_eq!(std::mem::size_of::<Value>(), 16);
        assert_eq!(std::mem::size_of::<Fields>(), 48);
        assert!(std::mem::size_of::<HeapObject>() <= 64);
    }
}
