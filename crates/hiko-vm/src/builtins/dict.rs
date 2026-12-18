//! VM-backed ordered dictionaries. Heap::alloc admits objects but never
//! collects during a builtin; the return value is rooted before the next GC.
use super::{BuiltinFn, Heap, HeapObject, Value, heap_alloc};
use crate::value::{DictRoot, GcRef};
use crate::vm::{TAG_CONS, TAG_NIL};
use hiko_dict::{Node, Store};
use smallvec::smallvec;
use std::cmp::Ordering;

#[cfg(test)]
mod tests;

pub(super) fn entries() -> &'static [(&'static str, BuiltinFn)] {
    &[
        ("dict_empty", empty),
        ("dict_get", get),
        ("dict_insert", insert),
        ("dict_remove", remove),
        ("dict_size", size),
        ("dict_to_list", to_list),
    ]
}

fn text(heap: &Heap, key: GcRef) -> Result<&str, String> {
    match heap.get(key)? {
        HeapObject::String(s) => Ok(s),
        _ => Err("Dict: expected String key".into()),
    }
}

// Keep the fallible algorithm interface local to this builtin family.
struct Storage<'a>(&'a mut Heap);
impl Store for Storage<'_> {
    type Handle = GcRef;
    type Value = Value;
    type Error = String;
    fn read(&mut self, h: GcRef) -> Result<Node<GcRef, Value>, String> {
        self.0.charge_host_work(1)?;
        match self.0.get(h)? {
            HeapObject::Dict(DictRoot(Some(n))) => Ok(*n),
            _ => Err("Dict: invalid child".into()),
        }
    }
    fn compare(&mut self, a: GcRef, b: GcRef) -> Result<Ordering, String> {
        let bytes = text(self.0, a)?.len().min(text(self.0, b)?.len());
        self.0.charge_host_work(1 + bytes as u64)?;
        Ok(text(self.0, a)?.cmp(text(self.0, b)?))
    }
    fn alloc(&mut self, node: Node<GcRef, Value>) -> Result<GcRef, String> {
        self.0.charge_host_work(1)?;
        self.0
            .alloc(HeapObject::Dict(DictRoot(Some(node))))
            .map_err(|e| e.to_string())
    }
    fn overflow() -> String {
        "Dict: size limit exceeded".into()
    }
}

fn arg(args: &[Value]) -> Result<GcRef, String> {
    match args {
        [Value::Heap(h)] => Ok(*h),
        _ => Err("Dict: expected heap argument".into()),
    }
}
fn root(heap: &mut Heap, h: GcRef) -> Result<Option<GcRef>, String> {
    heap.charge_host_work(1)?;
    match heap.get(h)? {
        HeapObject::Dict(DictRoot(n)) => Ok(n.map(|_| h)),
        _ => Err("Dict: expected dictionary".into()),
    }
}
fn pair(heap: &Heap, args: &[Value]) -> Result<(GcRef, GcRef), String> {
    if let HeapObject::Tuple(fields) = heap.get(arg(args)?)?
        && let [Value::Heap(key), Value::Heap(dict)] = fields.as_slice()
    {
        text(heap, *key)?;
        return Ok((*key, *dict));
    }
    Err("Dict: expected (String, Dict)".into())
}
fn empty(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    // The empty list witnesses the result variable without granting native
    // code a source of unconstrained polymorphic values.
    if !matches!(heap.get(arg(args)?)?, HeapObject::Data{tag,fields} if *tag==TAG_NIL && fields.is_empty())
    {
        return Err("Dict.empty: expected []".into());
    }
    heap.charge_host_work(1)?;
    heap_alloc(heap, HeapObject::Dict(DictRoot(None)))
}
fn get(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let (key, h) = pair(heap, args)?;
    let tree = root(heap, h)?;
    let value = hiko_dict::get(&mut Storage(heap), tree, key)?;
    crate::outcome::option(heap, value)
}
fn insert(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let (key, value, h) = match heap.get(arg(args)?)? {
        HeapObject::Tuple(fields)
            if let [Value::Heap(k), v, Value::Heap(d)] = fields.as_slice() =>
        {
            (*k, *v, *d)
        }
        _ => return Err("Dict.insert: expected (String, value, Dict)".into()),
    };
    text(heap, key)?;
    let tree = root(heap, h)?;
    hiko_dict::insert(&mut Storage(heap), tree, key, value).map(Value::Heap)
}
fn remove(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let (key, h) = pair(heap, args)?;
    let Some(tree) = root(heap, h)? else {
        return Ok(Value::Heap(h));
    };
    match hiko_dict::remove(&mut Storage(heap), Some(tree), key)? {
        Some(next) => Ok(Value::Heap(next)),
        None => heap_alloc(heap, HeapObject::Dict(DictRoot(None))),
    }
}
fn size(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    heap.charge_host_work(1)?;
    match heap.get(arg(args)?)? {
        HeapObject::Dict(DictRoot(n)) => Ok(Value::Int(n.map_or(0, |n| i64::from(n.size)))),
        _ => Err("Dict.size: expected dictionary".into()),
    }
}
fn to_list(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let tree = root(heap, arg(args)?)?;
    let mut list = heap_alloc(
        heap,
        HeapObject::Data {
            tag: TAG_NIL,
            fields: smallvec![],
        },
    )?;
    hiko_dict::visit(&mut Storage(heap), tree, true, &mut |s, k, v| {
        s.0.charge_host_work(2)?;
        let pair = heap_alloc(s.0, HeapObject::Tuple(smallvec![Value::Heap(k), v]))?;
        list = heap_alloc(
            s.0,
            HeapObject::Data {
                tag: TAG_CONS,
                fields: smallvec![pair, list],
            },
        )?;
        Ok(())
    })?;
    Ok(list)
}
