//! Syntax shared by native signature inference and the result-variable check.
use std::collections::BTreeSet;

#[derive(Debug)]
pub enum NativeType<'a> {
    Named(&'a str),
    Var(&'a str),
    Arrow(Box<Self>, Box<Self>),
    Tuple(Vec<Self>),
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
    /// obtain a value. A callback can supply its result, not its input.
    pub fn check_result_variables(&self) -> Result<(), String> {
        let mut supplied = BTreeSet::new();
        let mut result = self;
        while let Self::Arrow(arg, rest) = result {
            arg.supplied_vars(&mut supplied);
            result = rest;
        }
        let mut required = BTreeSet::new();
        result.result_vars(&mut required);
        if let Some(name) = required.difference(&supplied).next() {
            return Err(format!(
                "result type variable '{name}' is not supplied by an argument"
            ));
        }
        Ok(())
    }

    fn supplied_vars(&self, out: &mut BTreeSet<&'a str>) {
        match self {
            Self::Var(name) => {
                out.insert(name);
            }
            // All native postfix constructors carry their type argument.
            Self::Arrow(_, result) | Self::App(_, result) => result.supplied_vars(out),
            Self::Tuple(fields) => fields.iter().for_each(|field| field.supplied_vars(out)),
            Self::Named(_) => {}
        }
    }

    fn result_vars(&self, out: &mut BTreeSet<&'a str>) {
        match self {
            Self::Var(name) => {
                out.insert(name);
            }
            Self::Arrow(arg, result) => {
                arg.result_vars(out);
                result.result_vars(out);
            }
            Self::Tuple(fields) => fields.iter().for_each(|field| field.result_vars(out)),
            Self::App(_, value) => value.result_vars(out),
            Self::Named(_) => {}
        }
    }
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
        loop {
            self.skip_ws();
            let Some(name) = [
                "list",
                "pid",
                "BuiltinFiber.await_result",
                crate::OPTION_ABI.type_name,
            ]
            .into_iter()
            .find(|name| {
                self.rest().strip_prefix(name).is_some_and(|rest| {
                    !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                })
            }) else {
                return Ok(ty);
            };
            self.pos += name.len();
            ty = NativeType::App(name, Box::new(ty));
        }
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
}
