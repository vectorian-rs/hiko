use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

/// A proper, nonempty subrange of Int. Names are diagnostic only. Sharing
/// the descriptor keeps alias expansion independent of the name length.
#[derive(Debug)]
pub struct IntRange {
    name: String,
    lower: i64,
    upper: i64,
}

impl PartialEq for IntRange {
    fn eq(&self, other: &Self) -> bool {
        self.bounds() == other.bounds()
    }
}

impl IntRange {
    pub fn bounds(&self) -> (i64, i64) {
        (self.lower, self.upper)
    }

    pub(crate) fn named(&self, name: String) -> Type {
        Type::Range(Arc::new(Self { name, ..*self }))
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn contains(&self, value: i64) -> bool {
        (self.lower..=self.upper).contains(&value)
    }

    pub(crate) fn includes(&self, other: &Self) -> bool {
        self.lower <= other.lower && other.upper <= self.upper
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Con(String),
    Range(Arc<IntRange>),
    Var(u32),
    App(String, Vec<Type>),
    /// A function: argument, result, and the effect row of a call. The row
    /// is a `Row`, or a `Var` that stands for one.
    Arrow(Box<Type>, Box<Type>, Box<Type>),
    Tuple(Vec<Type>),
    /// Fields sorted by label spelling.
    Record(Vec<(String, Type)>),
    /// An effect row: the effects a call may perform, as sorted, distinct
    /// names, and a tail that stands for any further effects. `None` closes
    /// the row; otherwise the tail is a `Var` (or, before substitution is
    /// applied, another `Row`). Only appears as an arrow's row.
    Row(Vec<String>, Option<Box<Type>>),
}

/// Primitive types as `(surface name, internal constructor name)`.
///
/// Host signatures use the legacy lowercase names. Hiko source and
/// `Type::Con` both use the canonical names.
pub const PRIMITIVE_TYPES: &[(&str, &str)] = &[
    ("int", "Int"),
    ("float", "Float"),
    ("word", "Word"),
    ("bool", "Bool"),
    ("string", "String"),
    ("char", "Char"),
    ("unit", "Unit"),
    ("bytes", "Bytes"),
    ("rng", "Rng"),
];

#[derive(Debug, Clone)]
pub struct Scheme {
    pub vars: Vec<u32>,
    pub ty: Type,
}

impl Type {
    pub(crate) fn int_range(name: String, lower: i64, upper: i64) -> Option<Type> {
        if lower > upper {
            return None;
        }
        if (lower, upper) == (i64::MIN, i64::MAX) {
            return Some(Self::int());
        }
        Some(Self::Range(Arc::new(IntRange { name, lower, upper })))
    }

    pub fn int() -> Type {
        Type::Con("Int".into())
    }
    pub fn float() -> Type {
        Type::Con("Float".into())
    }
    pub fn word() -> Type {
        Type::Con("Word".into())
    }
    pub fn bool() -> Type {
        Type::Con("Bool".into())
    }
    pub fn string() -> Type {
        Type::Con("String".into())
    }
    pub fn char() -> Type {
        Type::Con("Char".into())
    }
    pub fn bytes() -> Type {
        Type::Con("Bytes".into())
    }
    pub fn rng() -> Type {
        Type::Con("Rng".into())
    }
    pub fn unit() -> Type {
        Type::Con("Unit".into())
    }
    /// A child process that returns an `elem`: `Pid(a)`. The parameter is
    /// what makes awaiting a child return the type it was spawned with.
    pub fn pid(elem: Type) -> Type {
        Type::App("pid".into(), vec![elem])
    }
    pub fn list(elem: Type) -> Type {
        Type::App("list".into(), vec![elem])
    }

    /// Resolve a primitive type in the host signature dialect.
    pub fn primitive(surface_name: &str) -> Option<Type> {
        use hiko_builtin_meta::IntegerDomain;
        if let Some(domain) = IntegerDomain::from_name(surface_name) {
            return Self::source_primitive(match domain {
                IntegerDomain::Natural => "Natural",
                IntegerDomain::Positive => "Positive",
            });
        }
        PRIMITIVE_TYPES
            .iter()
            .find(|(surface, _)| *surface == surface_name)
            .map(|(_, internal)| Type::Con((*internal).into()))
    }

    fn range_minimum(name: &str) -> Option<i64> {
        match name {
            "Natural" => Some(0),
            "Positive" => Some(1),
            _ => None,
        }
    }

    pub(crate) fn source_primitive(name: &str) -> Option<Type> {
        if let Some(min) = Self::range_minimum(name) {
            return Self::int_range(name.into(), min, i64::MAX);
        }
        Self::is_source_primitive(name).then(|| Type::Con(name.into()))
    }

    pub(crate) fn is_source_primitive(name: &str) -> bool {
        Self::range_minimum(name).is_some()
            || PRIMITIVE_TYPES
                .iter()
                .any(|(_, canonical)| *canonical == name)
    }

    pub fn arrow(from: Type, to: Type, row: Type) -> Type {
        Type::Arrow(Box::new(from), Box::new(to), Box::new(row))
    }

    /// The row `{labels | tail}`.
    pub fn row(mut labels: Vec<String>, tail: Option<Type>) -> Type {
        labels.sort();
        labels.dedup();
        Type::Row(labels, tail.map(Box::new))
    }

    /// The row `{| v}`: no known effects, open.
    pub fn open_row(v: u32) -> Type {
        Type::Row(Vec::new(), Some(Box::new(Type::Var(v))))
    }

    pub fn is_equality(&self) -> bool {
        match self {
            Type::Range(_) => true,
            Type::Con(n) => matches!(
                n.as_str(),
                "Int" | "Float" | "Word" | "Bool" | "String" | "Char" | "Unit" | "Bytes"
            ),
            // Process identity: any two pids compare, whatever they return.
            Type::App(n, _) => n == "pid",
            Type::Var(_) => false, // conservative: block until resolved to a concrete equality type
            Type::Tuple(elems) => elems.iter().all(|e| e.is_equality()),
            Type::Record(fields) => fields.iter().all(|(_, t)| t.is_equality()),
            _ => false,
        }
    }

    /// Whether later unification could still make `self` an equality type.
    pub fn may_be_equality(&self) -> bool {
        match self {
            Type::Var(_) => true,
            Type::Tuple(elems) => elems.iter().all(|e| e.may_be_equality()),
            Type::Record(fields) => fields.iter().all(|(_, t)| t.may_be_equality()),
            _ => self.is_equality(),
        }
    }

    /// The type variables in `self`, in order of first occurrence.
    pub fn free_vars(&self) -> Vec<u32> {
        let mut vars = Vec::new();
        self.collect_free_vars(&mut vars, &mut HashSet::new());
        vars
    }

    fn display_name(name: &str) -> &str {
        if let Some(abi) = hiko_builtin_meta::datatype_abi_by_key(name) {
            return abi.source_name;
        }
        let surface = if name.starts_with('$') {
            name.split_once(':').map_or(name, |(_, surface)| surface)
        } else {
            name
        };
        match surface {
            "list" => "List",
            "pid" => "Pid",
            _ => hiko_builtin_meta::runtime_source_type_name(
                surface.strip_prefix('\'').unwrap_or(surface),
            ),
        }
    }

    fn diagnostic_name<'a>(name: &'a str, extension_names: &'a HashMap<String, String>) -> &'a str {
        extension_names
            .get(name)
            .map_or_else(|| Self::display_name(name), String::as_str)
    }

    pub(crate) fn display_with(mut self, extension_names: &HashMap<String, String>) -> String {
        if !extension_names.is_empty() {
            self.visit_display_names(&mut |name| {
                if let Some(spelling) = extension_names.get(name.as_str()) {
                    name.clone_from(spelling);
                }
            });
        }
        self.to_string()
    }

    /// Qualify only colliding display names in a mismatch. These owned,
    /// already-applied types are diagnostic copies, never inference identities.
    pub(crate) fn display_mismatch(
        mut expected: Type,
        mut found: Type,
        extension_names: &HashMap<String, String>,
        origin: impl Fn(&str) -> String,
    ) -> (String, String) {
        let mut names = HashMap::new();
        let mut ambiguous = HashSet::new();
        let mut record = |name: &mut String| {
            let surface = Self::diagnostic_name(name, extension_names).to_owned();
            if names
                .insert(surface.clone(), name.clone())
                .is_some_and(|old| old != *name)
            {
                ambiguous.insert(surface);
            }
        };
        expected.visit_display_names(&mut record);
        found.visit_display_names(&mut record);
        let qualify = &mut |name: &mut String| {
            let surface = Self::diagnostic_name(name, extension_names);
            if ambiguous.contains(surface) {
                *name = format!("[{}] {surface}", origin(name));
            } else if let Some(spelling) = extension_names.get(name.as_str()) {
                name.clone_from(spelling);
            }
        };
        expected.visit_display_names(qualify);
        found.visit_display_names(qualify);
        (expected.to_string(), found.to_string())
    }

    fn visit_display_names(&mut self, visit: &mut impl FnMut(&mut String)) {
        match self {
            Type::Con(name) => visit(name),
            Type::App(name, args) => {
                visit(name);
                for arg in args {
                    arg.visit_display_names(visit);
                }
            }
            Type::Arrow(from, to, _) => {
                from.visit_display_names(visit);
                to.visit_display_names(visit);
            }
            Type::Record(fields) => fields
                .iter_mut()
                .for_each(|(_, ty)| ty.visit_display_names(visit)),
            Type::Tuple(types) => {
                for ty in types {
                    ty.visit_display_names(visit);
                }
            }
            Type::Row(_, tail) => {
                if let Some(tail) = tail {
                    tail.visit_display_names(visit);
                }
            }
            Type::Var(_) | Type::Range(_) => {}
        }
    }

    fn collect_free_vars(&self, vars: &mut Vec<u32>, seen: &mut HashSet<u32>) {
        match self {
            Type::Var(v) => {
                if seen.insert(*v) {
                    vars.push(*v);
                }
            }
            Type::Arrow(a, b, row) => {
                a.collect_free_vars(vars, seen);
                b.collect_free_vars(vars, seen);
                row.collect_free_vars(vars, seen);
            }
            Type::Row(_, tail) => {
                if let Some(tail) = tail {
                    tail.collect_free_vars(vars, seen);
                }
            }
            Type::Record(fields) => fields
                .iter()
                .for_each(|(_, ty)| ty.collect_free_vars(vars, seen)),
            Type::Tuple(ts) | Type::App(_, ts) => {
                for t in ts {
                    t.collect_free_vars(vars, seen);
                }
            }
            Type::Con(_) | Type::Range(_) => {}
        }
    }
}

impl Scheme {
    pub fn mono(ty: Type) -> Scheme {
        Scheme { vars: vec![], ty }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Range(r) => f.write_str(&r.name),
            Type::Con(name) => write!(f, "{}", Type::display_name(name)),
            Type::Var(v) => {
                let c = (b'a' + (*v % 26) as u8) as char;
                let suffix = if *v >= 26 {
                    format!("{}", *v / 26)
                } else {
                    String::new()
                };
                write!(f, "{c}{suffix}")
            }
            // Rows are not printed yet (effect typing, stage 1).
            Type::Arrow(a, b, _) => match a.as_ref() {
                Type::Arrow(..) => write!(f, "({a}) -> {b}"),
                _ => write!(f, "{a} -> {b}"),
            },
            Type::Row(labels, tail) => {
                write!(f, "{{{}", labels.join(", "))?;
                if let Some(tail) = tail {
                    let bar = if labels.is_empty() { "| " } else { " | " };
                    write!(f, "{bar}{tail}")?;
                }
                write!(f, "}}")
            }
            Type::Record(fields) => {
                write!(f, "{{")?;
                for (i, (name, ty)) in fields.iter().enumerate() {
                    if i != 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{name} : {ty}")?;
                }
                write!(f, "}}")
            }
            Type::Tuple(ts) => {
                for (i, t) in ts.iter().enumerate() {
                    if i > 0 {
                        write!(f, " * ")?;
                    }
                    match t {
                        Type::Arrow(..) | Type::Tuple(_) => write!(f, "({t})")?,
                        _ => write!(f, "{t}")?,
                    }
                }
                Ok(())
            }
            Type::App(name, args) => {
                write!(f, "{}(", Type::display_name(name))?;
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{a}")?;
                }
                write!(f, ")")
            }
        }
    }
}

#[cfg(test)]
mod diagnostic_tests {
    use super::*;

    #[test]
    fn mismatch_qualifies_colliding_names_inside_products_applications_and_arrows() {
        let left = Type::App("$source1:Box.T".into(), vec![Type::int()]);
        let right = Type::App("$source2:Box.T".into(), vec![Type::bool()]);
        let (expected, found) = Type::display_mismatch(
            Type::Tuple(vec![
                Type::list(left.clone()),
                Type::arrow(left, Type::unit(), Type::row(vec![], None)),
            ]),
            Type::list(right),
            &HashMap::new(),
            |name| {
                if name.starts_with("$source1:") {
                    "Acme.Box"
                } else {
                    "Other.Box"
                }
                .to_string()
            },
        );
        assert!(expected.contains("[Acme.Box] Box.T(Int)"), "{expected}");
        assert!(found.contains("[Other.Box] Box.T(Bool)"), "{found}");
        assert!(!expected.contains("$source") && !found.contains("$source"));
    }

    #[test]
    fn unambiguous_mismatch_spelling_is_unchanged() {
        let extension_names = HashMap::new();
        let (expected, found) =
            Type::display_mismatch(Type::int(), Type::string(), &extension_names, |_| {
                panic!("unambiguous names need no origin")
            });
        assert_eq!((expected.as_str(), found.as_str()), ("Int", "String"));
        let same = Type::Con("$source1:Box.T".into());
        let (expected, found) =
            Type::display_mismatch(same.clone(), Type::list(same), &extension_names, |_| {
                panic!("the same nominal identity is not ambiguous")
            });
        assert_eq!(
            (expected.as_str(), found.as_str()),
            ("Box.T", "List(Box.T)")
        );
    }
}
