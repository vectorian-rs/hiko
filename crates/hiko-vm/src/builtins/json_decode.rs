//! One DOM decoder for Std.Json and HTTP. Preserve serde_json's parse order:
//! enter a container only when deserialize_any has consumed its opening token.
use hiko_builtin_meta::JsonPosition;
use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};
use std::{cell::Cell, fmt};

#[derive(Clone, Copy)]
struct Node<'a> {
    depth: u8,
    refused: &'a Cell<bool>,
}

impl Node<'_> {
    fn child<E: Error>(self) -> Result<Self, E> {
        if self.depth == 127 {
            self.refused.set(true);
            return Err(E::custom("JSON nesting limit exceeded"));
        }
        Ok(Self {
            depth: self.depth + 1,
            ..self
        })
    }
}

impl<'de> DeserializeSeed<'de> for Node<'_> {
    type Value = Value;
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Node<'_> {
    type Value = Value;
    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a JSON value")
    }
    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_bool<E>(self, b: bool) -> Result<Value, E> {
        Ok(Value::Bool(b))
    }
    fn visit_i64<E>(self, n: i64) -> Result<Value, E> {
        Ok(n.into())
    }
    fn visit_u64<E>(self, n: u64) -> Result<Value, E> {
        Ok(n.into())
    }
    fn visit_f64<E: Error>(self, n: f64) -> Result<Value, E> {
        Number::from_f64(n)
            .map(Value::Number)
            .ok_or_else(|| E::custom("non-finite JSON number"))
    }
    fn visit_str<E>(self, s: &str) -> Result<Value, E> {
        Ok(s.into())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let child = self.child()?;
        let mut values = Vec::new();
        while let Some(value) = seq.next_element_seed(child)? {
            values.push(value);
        }
        Ok(Value::Array(values))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let child = self.child()?;
        let mut object = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            object.insert(key, map.next_value_seed(child)?);
        }
        Ok(Value::Object(object))
    }
}

pub(crate) fn decode(text: &str) -> Result<Result<Value, JsonPosition>, String> {
    let mut de = serde_json::Deserializer::from_str(text);
    // Replace the default guard (which returns an untyped syntax error) with
    // Node::child at precisely the same depth. Both recursive edges use it.
    de.disable_recursion_limit();
    let refused = Cell::new(false);
    let root = Node {
        depth: 0,
        refused: &refused,
    };
    match root
        .deserialize(&mut de)
        .and_then(|value| de.end().map(|()| value))
    {
        Ok(value) => Ok(Ok(value)),
        Err(_) if refused.get() => Err("JSON nesting limit exceeded".into()),
        Err(e) => Ok(Err(JsonPosition {
            line: e.line() as i64,
            column: e.column() as i64,
        })),
    }
}

#[cfg(test)]
#[path = "../../tests/common/decoder_child.rs"]
pub(super) mod decoder_child;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_order_and_depth() {
        decoder_child::isolated("parser", || {
            for (start, end) in [("[", "]"), (r#"{"x":"#, "}")] {
                let nested = |n| format!("{}0{}", start.repeat(n), end.repeat(n));
                assert!(decode(&nested(127)).unwrap().is_ok());
                assert!(decode(&nested(128)).is_err());
                assert!(decode(&format!("[?,{}]", nested(128))).unwrap().is_err());
                assert!(decode(&format!("{}?", start.repeat(128))).is_err());
                let deep = nested(126);
                assert!(decode(&format!("[{deep},")).unwrap().is_err());
                assert_eq!(
                    decode(&format!(r#"{{"x":{deep},"x":7}}"#))
                        .unwrap()
                        .unwrap()["x"],
                    7
                );
            }
        });
    }

    #[test]
    fn dom_and_diagnostics_match_serde() {
        for text in [
            r#"{"k":1,"k":-0,"s":"\u00e9"}"#,
            "[1e50,18446744073709551615]",
            "1e9999",
            "true 0",
            "",
            "[1,]",
            "{\n x",
        ] {
            let expected = serde_json::from_str::<Value>(text).map_err(|e| JsonPosition {
                line: e.line() as i64,
                column: e.column() as i64,
            });
            assert_eq!(decode(text).unwrap(), expected, "{text}");
        }
    }
}
