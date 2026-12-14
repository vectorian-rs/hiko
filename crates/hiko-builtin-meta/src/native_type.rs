//! Syntax shared by native signature inference and the result-variable check.
use std::collections::BTreeSet;

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NativeType<'a> {
    Named(&'a str),
    Var(&'a str),
    Arrow(Box<Self>, Box<Self>),
    Tuple(Vec<Self>),
    /// A postfix constructor, by the type identity it lowers to.
    App(&'static str, Box<Self>),
}

/// A scalar refinement of the native signed integer representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntegerDomain {
    Natural,
    Positive,
}

impl IntegerDomain {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "natural" => Some(Self::Natural),
            "positive" => Some(Self::Positive),
            _ => None,
        }
    }

    pub fn contains(self, value: i64) -> bool {
        match self {
            Self::Natural => value >= 0,
            Self::Positive => value > 0,
        }
    }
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

    fn mentions_domain(&self) -> bool {
        match self {
            Self::Named(name) => IntegerDomain::from_name(name).is_some(),
            Self::Var(_) => false,
            Self::App(_, inner) => inner.mentions_domain(),
            Self::Tuple(fields) => fields.iter().any(Self::mentions_domain),
            Self::Arrow(input, output) => input.mentions_domain() || output.mentions_domain(),
        }
    }

    /// One VM builtin invocation consumes exactly one argument.
    pub fn result_domain(&self) -> Result<Option<IntegerDomain>, String> {
        let Self::Arrow(_, result) = self else {
            return Err("expected a native function".into());
        };
        match result.as_ref() {
            Self::Named(name) => Ok(IntegerDomain::from_name(name)),
            ty if ty.mentions_domain() => Err("unsupported nested integer domain result".into()),
            _ => Ok(None),
        }
    }

    /// Check the same signature before type binding and VM configuration.
    pub fn parse_extension(name: &str, input: &'a str) -> Result<Self, String> {
        let invalid = |err: &str| format!("invalid type for extension builtin '{name}': {err}");
        let ty = Self::parse(input).map_err(|err| invalid(&err))?;
        if ty.mentions_domain() {
            return Err(invalid(
                "Natural and Positive are reserved for core native signatures",
            ));
        }
        Ok(ty)
    }

    /// Index the values a native can obtain, then check each result position.
    /// A PID is one indivisible value to an extension, not a source of its payload.
    pub fn check_result_variables(&self, host: NativeHost) -> Result<(), String> {
        let mut args = Vec::new();
        let mut result = self;
        while let Self::Arrow(arg, rest) = result {
            args.push(arg.as_ref());
            result = rest;
        }

        let mut supplied = BTreeSet::new();
        while let Some(ty) = args.pop() {
            match ty {
                Self::Tuple(fields) => args.extend(fields),
                Self::App(key, value) if host == NativeHost::Builtin || carries_data(key) => {
                    args.push(value);
                }
                Self::Var(_) | Self::App("pid", _) => {
                    supplied.insert(ty);
                }
                // Only builtins can call a callback, and only if its input is concrete.
                Self::Arrow(input, output)
                    if host == NativeHost::Builtin && input.requirements(host).next().is_none() =>
                {
                    args.push(output);
                }
                Self::App(..) | Self::Arrow(..) | Self::Named(_) => {}
            }
        }

        for required in result.requirements(host) {
            if !supplied.contains(required) {
                return Err(match required {
                    Self::Var(name) => {
                        format!("result type variable '{name}' is not supplied by an argument")
                    }
                    _ => "result pid must match the exact pid type supplied by an argument".into(),
                });
            }
        }
        Ok(())
    }

    /// Builtins must supply each variable. Extensions must also supply whole
    /// handles: stop at the outer PID even when the child itself returns a PID.
    fn requirements(&self, host: NativeHost) -> impl Iterator<Item = &Self> {
        let mut pending = vec![self];
        std::iter::from_fn(move || {
            while let Some(ty) = pending.pop() {
                match ty {
                    Self::Var(_) => return Some(ty),
                    Self::App("pid", _) if host == NativeHost::Extension => return Some(ty),
                    Self::App(_, value) => pending.push(value),
                    Self::Arrow(arg, result) => pending.extend([result.as_ref(), arg.as_ref()]),
                    Self::Tuple(fields) => pending.extend(fields.iter().rev()),
                    Self::Named(_) => {}
                }
            }
            None
        })
    }
}

/// Constructors whose payload an extension can read without invoking the runtime.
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
    fn natural_positive_result_guards_reject_unchecked_shapes() {
        for ty in [
            "unit -> natural list",
            "int -> positive * int",
            "unit -> int -> positive",
            "unit -> natural pid",
        ] {
            assert!(
                NativeType::parse(ty).unwrap().result_domain().is_err(),
                "{ty}"
            );
        }
        assert_eq!(
            NativeType::parse("natural -> int").unwrap().result_domain(),
            Ok(None)
        );
    }

    #[test]
    fn arguments_only_supply_values_in_their_output_positions() {
        // (signature, accepted for a builtin, accepted for an extension)
        for (signature, builtin, extension) in [
            ("'a -> 'a", true, true),
            ("('a list * int) -> 'a", true, true),
            ("'a Option.option -> 'a", true, true),
            ("'a pid -> 'a", true, false),
            ("'a pid -> 'a pid", true, true),
            ("'a pid list -> 'a pid list", true, true),
            (
                "('a * int) pid Option.option -> ('a * int) pid list",
                true,
                true,
            ),
            ("'a pid * 'a -> 'a pid * 'a", true, true),
            ("'a pid -> 'a pid * 'a", true, false),
            ("'a pid list -> 'a list pid", true, false),
            ("'a pid pid -> 'a pid", true, false),
            ("'a pid pid -> 'a pid pid", true, true),
            ("int pid -> string pid", true, false),
            ("'a pid -> 'a pid * 'a list pid", true, false),
            ("'a pid * 'b -> 'b pid", true, false),
            ("(unit -> 'a pid) -> 'a pid", true, false),
            ("'a pid -> 'b pid", false, false),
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
