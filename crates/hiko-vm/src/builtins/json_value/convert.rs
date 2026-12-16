//! Postorder conversion of the depth-checked DOM. The HTTP worker has no
//! VM heap; Std.Json must retain its heap checks and allocation order.
use super::*;
#[cfg(feature = "builtin-http")]
use crate::sendable::SendableValue;
use serde_json::Value as Json;
#[cfg(feature = "builtin-json")]
use smallvec::smallvec;

#[cfg(test)]
mod growth;
#[cfg(test)]
mod tests;

enum Children<'a> {
    Array(std::slice::Iter<'a, Json>),
    Object(serde_json::map::Iter<'a>),
}

struct Frame<'a, T> {
    children: Children<'a>,
    items: Vec<T>,
    // Allocate the key before visiting its value, the pair after it.
    key: Option<T>,
    #[cfg(test)]
    _buffer: growth::Buffer,
}

impl<'a, T> Frame<'a, T> {
    fn push(
        stack: &mut Vec<Self>,
        children: Children<'a>,
        target: &impl Target<Item = T>,
    ) -> Result<(), String> {
        // Only actual DOM entries, never a count from the wire.
        let len = match &children {
            Children::Array(a) => a.len(),
            Children::Object(m) => m.len(),
        };
        target.check_capacity(len)?;
        let mut items = Vec::new();
        items
            .try_reserve_exact(len)
            .map_err(|_| "JSON container allocation failed")?;
        stack
            .try_reserve(1)
            .map_err(|_| "JSON frame allocation failed")?;
        stack.push(Self {
            children,
            items,
            key: None,
            #[cfg(test)]
            _buffer: growth::Buffer::open(len),
        });
        Ok(())
    }
}

// Only output construction differs. The walk owns ordering and depth, and
// passes each completed child to its parent once.
trait Target {
    type Item;
    fn check_capacity(&self, len: usize) -> Result<(), String>;
    fn string(&mut self, text: &str) -> Result<Self::Item, String>;
    fn pair(&mut self, key: Self::Item, value: Self::Item) -> Result<Self::Item, String>;
    fn data(&mut self, node: Node<Self::Item>) -> Result<Self::Item, String>;
}

enum Node<T> {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(T),
    Container(u16, Vec<T>),
}

fn convert<T: Target>(root: &Json, target: &mut T) -> Result<T::Item, String> {
    let mut stack: Vec<Frame<'_, T::Item>> = Vec::new();
    let mut next = root;
    'visit: loop {
        #[cfg(test)]
        growth::visit();
        let mut completed = match next {
            Json::Null => Some(target.data(Node::Null)?),
            Json::Bool(b) => Some(target.data(Node::Bool(*b))?),
            Json::Number(n) => {
                let number = match n.as_i64() {
                    Some(i) => Node::Int(i),
                    None => Node::Float(
                        n.as_f64()
                            .ok_or_else(|| format!("json number not representable as f64: {n}"))?,
                    ),
                };
                Some(target.data(number)?)
            }
            Json::String(s) => {
                let text = target.string(s)?;
                Some(target.data(Node::String(text))?)
            }
            Json::Array(a) => {
                Frame::push(&mut stack, Children::Array(a.iter()), target)?;
                None
            }
            Json::Object(m) => {
                Frame::push(&mut stack, Children::Object(m.iter()), target)?;
                None
            }
        };
        // Finish exhausted ancestors until a sibling is available. Frames
        // borrow the DOM, so early returns never own unvisited subtrees.
        while let Some(frame) = stack.last_mut() {
            if let Some(value) = completed.take() {
                frame.items.push(match frame.key.take() {
                    Some(key) => target.pair(key, value)?,
                    None => value,
                });
            }
            let (tag, child) = match &mut frame.children {
                Children::Array(iter) => (TAG_JARRAY, iter.next().map(|v| (None, v))),
                Children::Object(iter) => (TAG_JOBJECT, iter.next().map(|(k, v)| (Some(k), v))),
            };
            if let Some((key, child)) = child {
                #[cfg(test)]
                growth::advance();
                if let Some(key) = key {
                    frame.key = Some(target.string(key)?);
                }
                next = child;
                continue 'visit;
            }
            let frame = stack.pop().expect("exhausted frame is still on stack");
            completed = Some(target.data(Node::Container(tag, frame.items))?);
        }
        return Ok(completed.expect("completed root"));
    }
}

#[cfg(feature = "builtin-json")]
pub(crate) fn json_to_hiko(val: &Json, heap: &mut Heap) -> Result<Value, String> {
    convert(val, heap)
}

#[cfg(feature = "builtin-json")]
impl Target for Heap {
    type Item = Value;
    fn check_capacity(&self, len: usize) -> Result<(), String> {
        check_value_vec_capacity(self, "json_parse", len)
    }
    fn string(&mut self, text: &str) -> Result<Value, String> {
        #[cfg(test)]
        growth::copy(text);
        heap_alloc(self, HeapObject::String(text.into()))
    }
    fn pair(&mut self, key: Value, value: Value) -> Result<Value, String> {
        heap_alloc(self, HeapObject::Tuple(smallvec![key, value]))
    }
    fn data(&mut self, node: Node<Value>) -> Result<Value, String> {
        let (tag, fields) = match node {
            Node::Null => (TAG_JNULL, smallvec![]),
            Node::Bool(b) => (TAG_JBOOL, smallvec![Value::Bool(b)]),
            Node::Int(i) => (TAG_JINT, smallvec![Value::Int(i)]),
            Node::Float(f) => (TAG_JFLOAT, smallvec![Value::Float(f)]),
            Node::String(text) => (TAG_JSTR, smallvec![text]),
            Node::Container(tag, items) => (tag, smallvec![alloc_list(self, items)?]),
        };
        heap_alloc(self, HeapObject::Data { tag, fields })
    }
}

#[cfg(feature = "builtin-http")]
pub(crate) fn json_value_to_sendable(val: &Json) -> Result<SendableValue, String> {
    convert(val, &mut Http)
}

#[cfg(feature = "builtin-http")]
struct Http;

#[cfg(feature = "builtin-http")]
impl Target for Http {
    type Item = SendableValue;
    fn check_capacity(&self, _: usize) -> Result<(), String> {
        Ok(())
    }
    fn string(&mut self, text: &str) -> Result<SendableValue, String> {
        #[cfg(test)]
        growth::copy(text);
        Ok(SendableValue::String(text.into()))
    }
    fn pair(&mut self, key: SendableValue, value: SendableValue) -> Result<SendableValue, String> {
        Ok(SendableValue::Tuple(vec![key, value]))
    }
    fn data(&mut self, node: Node<SendableValue>) -> Result<SendableValue, String> {
        use SendableValue as S;
        let (tag, fields) = match node {
            Node::Null => (TAG_JNULL, vec![]),
            Node::Bool(b) => (TAG_JBOOL, vec![S::Bool(b)]),
            Node::Int(i) => (TAG_JINT, vec![S::Int(i)]),
            Node::Float(f) => (TAG_JFLOAT, vec![S::Float(f)]),
            Node::String(text) => (TAG_JSTR, vec![text]),
            Node::Container(tag, items) => (tag, vec![S::List(items)]),
        };
        Ok(S::Data { tag, fields })
    }
}
