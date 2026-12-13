//! Syntax shared by native signature inference and the result-variable check.
use std::collections::BTreeSet;

#[derive(Debug)]
pub enum NativeType<'a> {
    Named(&'a str),
    Var(&'a str),
    Arrow(Box<Self>, Box<Self>),
    Tuple(Vec<Self>),
    /// A postfix constructor, by the type identity it lowers to.
    App(&'static str, Box<Self>),
}

impl<'a> NativeType<'a> {
    pub fn parse(input: &'a str) -> Result<Self, String> {
        let mut parser = Parser { input, pos: 0 };
        let ty = parser.arrow()?;
        parser.skip_ws();
        if !parser.rest().is_empty() {
            return Err(format!("unexpected trailing input at byte {}", parser.pos));
        }
        Ok(ty)
    }

    /// Reject result variables that a native has no argument from which to
    /// obtain a value.
    pub fn check_result_variables(&self, host: NativeHost) -> Result<(), String> {
        let mut supplied = BTreeSet::new();
        let mut result = self;
        while let Self::Arrow(arg, rest) = result {
            arg.supplied_vars(host, &mut supplied);
            result = rest;
        }
        let mut required = BTreeSet::new();
        result.vars(&mut required);
        if let Some(name) = required.difference(&supplied).next() {
            return Err(format!(
                "result type variable '{name}' is not supplied by an argument"
            ));
        }
        Ok(())
    }

    fn supplied_vars(&self, host: NativeHost, out: &mut BTreeSet<&'a str>) {
        match self {
            Self::Var(name) => {
                out.insert(name);
            }
            Self::Tuple(fields) => fields
                .iter()
                .for_each(|field| field.supplied_vars(host, out)),
            // A builtin can read any constructor's argument, awaiting a pid.
            Self::App(key, value) if host == NativeHost::Builtin || carries_data(key) => {
                value.supplied_vars(host, out)
            }
            // A builtin calls a callback only when it can build the input:
            // one that names no type variable.
            Self::Arrow(input, output) if host == NativeHost::Builtin => {
                let mut input_vars = BTreeSet::new();
                input.vars(&mut input_vars);
                if input_vars.is_empty() {
                    output.supplied_vars(host, out);
                }
            }
            Self::App(..) | Self::Arrow(..) | Self::Named(_) => {}
        }
    }

    fn vars(&self, out: &mut BTreeSet<&'a str>) {
        match self {
            Self::Var(name) => {
                out.insert(name);
            }
            Self::Arrow(arg, result) => {
                arg.vars(out);
                result.vars(out);
            }
            Self::Tuple(fields) => fields.iter().for_each(|field| field.vars(out)),
            Self::App(_, value) => value.vars(out),
            Self::Named(_) => {}
        }
    }
}

/// Constructors an extension can read its type argument from. Any other,
/// such as `pid` or a constructor added later, supplies nothing.
fn carries_data(key: &str) -> bool {
    matches!(key, "list" | "BuiltinFiber.await_result") || key == crate::OPTION_ABI.type_key
}

/// Who implements a native, which decides how it can obtain a result value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeHost {
    /// Runs inside the runtime: it can await a process and call a callback.
    Builtin,
    /// Only reads its argument data.
    Extension,
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn arrow(&mut self) -> Result<NativeType<'a>, String> {
        let lhs = self.tuple()?;
        if self.consume("->") {
            Ok(NativeType::Arrow(Box::new(lhs), Box::new(self.arrow()?)))
        } else {
            Ok(lhs)
        }
    }

    fn tuple(&mut self) -> Result<NativeType<'a>, String> {
        let first = self.app()?;
        if !self.consume("*") {
            return Ok(first);
        }
        let mut fields = vec![first, self.app()?];
        while self.consume("*") {
            fields.push(self.app()?);
        }
        Ok(NativeType::Tuple(fields))
    }

    fn app(&mut self) -> Result<NativeType<'a>, String> {
        let mut ty = self.atom()?;
        while let Some((_, key)) = postfix_constructors().find(|(word, _)| self.consume_word(word))
        {
            ty = NativeType::App(key, Box::new(ty));
        }
        Ok(ty)
    }

    fn atom(&mut self) -> Result<NativeType<'a>, String> {
        if self.consume("(") {
            let ty = self.arrow()?;
            if !self.consume(")") {
                return Err("expected ')'".into());
            }
            return Ok(ty);
        }
        let var = self.consume("'");
        self.skip_ws();
        let name = self.rest();
        let len = name
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'.')
            .count();
        if len == 0 {
            return Err(format!("expected identifier at byte {}", self.pos));
        }
        self.pos += len;
        Ok(if var {
            NativeType::Var(&name[..len])
        } else {
            NativeType::Named(&name[..len])
        })
    }

    fn rest(&self) -> &'a str {
        &self.input[self.pos..]
    }

    fn skip_ws(&mut self) {
        self.pos = self.input.len() - self.rest().trim_start().len();
    }

    fn consume(&mut self, token: &str) -> bool {
        self.skip_ws();
        if self.rest().starts_with(token) {
            self.pos += token.len();
            true
        } else {
            false
        }
    }

    fn consume_word(&mut self, word: &str) -> bool {
        self.skip_ws();
        let whole = self
            .rest()
            .strip_prefix(word)
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'));
        if whole {
            self.pos += word.len();
        }
        whole
    }
}

/// Postfix constructor spellings with the type identity each lowers to.
/// Arity-1 runtime types come from their registry.
fn postfix_constructors() -> impl Iterator<Item = (&'static str, &'static str)> {
    [
        ("list", "list"),
        ("pid", "pid"),
        (crate::OPTION_ABI.type_name, crate::OPTION_ABI.type_key),
    ]
    .into_iter()
    .chain(
        crate::runtime_type_arities()
            .filter(|&(_, arity)| arity == 1)
            .map(|(key, _)| (key, key)),
    )
}

#[cfg(test)]
mod tests {
    use super::{NativeHost, NativeType};

    #[test]
    fn arguments_only_supply_values_in_their_output_positions() {
        // (signature, accepted for a builtin, accepted for an extension)
        for (signature, builtin, extension) in [
            ("'a -> 'a", true, true),
            ("('a list * int) -> 'a", true, true),
            ("'a Option.option -> 'a", true, true),
            ("'a pid -> 'a", true, false),
            ("(unit -> 'a) -> 'a pid", true, false),
            ("(unit -> 'a list) -> 'a", true, false),
            ("('b -> 'a) * 'b list -> 'a", false, false),
            ("unit -> 'a", false, false),
            ("'a -> 'b", false, false),
            ("('a -> unit) -> 'a", false, false),
            ("(('a -> unit) * int) -> 'a", false, false),
            ("('a -> 'a) -> 'a", false, false),
            ("('b -> 'a) -> 'a", false, false),
        ] {
            let ty = NativeType::parse(signature).unwrap();
            for (host, expected) in [
                (NativeHost::Builtin, builtin),
                (NativeHost::Extension, extension),
            ] {
                assert_eq!(
                    ty.check_result_variables(host).is_ok(),
                    expected,
                    "{signature} for {host:?}"
                );
            }
        }
    }
}
