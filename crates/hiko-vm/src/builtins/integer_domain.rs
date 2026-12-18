//! Pure, checked representation bridges. Raw calls must enforce the same
//! input ranges as the Std facades, even without a source type checker.
use crate::heap::Heap;
use crate::value::{BuiltinFn, Value};
use hiko_builtin_meta::IntegerDomain;

pub(super) const ENTRIES: &[(&str, BuiltinFn)] = &[
    ("natural_of_int", natural),
    ("natural_to_int", natural),
    ("positive_of_int", positive),
    ("positive_to_natural", positive),
];

fn natural(args: &[Value], _: &mut Heap) -> Result<Value, String> {
    checked(args, IntegerDomain::Natural)
}

fn positive(args: &[Value], _: &mut Heap) -> Result<Value, String> {
    checked(args, IntegerDomain::Positive)
}

fn checked(args: &[Value], domain: IntegerDomain) -> Result<Value, String> {
    match args {
        [Value::Int(n)] if domain.contains(*n) => Ok(Value::Int(*n)),
        _ => Err(format!("expected an integer in the {domain:?} range")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_positive_raw_arguments_require_in_range_ints() {
        let mut heap = Heap::new();
        for &(name, bridge) in ENTRIES {
            for arg in [Value::Unit, Value::Int(i64::MIN), Value::Int(-1)] {
                assert!(bridge(&[arg], &mut heap).is_err(), "{name}");
            }
            assert_eq!(
                bridge(&[Value::Int(0)], &mut heap).is_ok(),
                name.starts_with("natural")
            );
            for n in [1, i64::MAX] {
                assert!(matches!(bridge(&[Value::Int(n)], &mut heap), Ok(Value::Int(v)) if v == n));
            }
        }
    }
}
