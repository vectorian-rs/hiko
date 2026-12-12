use super::{ALL_FAMILIES, NativeType, builtin_type_signature};

#[test]
fn returning_native_results_only_use_supplied_type_variables() {
    // panic never returns. This exception is limited to the compiler's
    // own builtin table, not a name an extension can choose.
    let mut invalid = Vec::new();
    for meta in ALL_FAMILIES.iter().flat_map(|(_, family)| *family) {
        let signature = builtin_type_signature(meta.name)
            .unwrap_or_else(|| panic!("missing signature for {}", meta.name));
        let ty = NativeType::parse(signature.ty).unwrap();
        if meta.name != "panic"
            && let Err(err) = ty.check_result_variables()
        {
            invalid.push((meta.name, err));
        }
    }
    assert!(
        invalid.is_empty(),
        "invalid native result variables: {invalid:?}"
    );
}

#[test]
fn arguments_only_supply_values_in_their_output_positions() {
    for signature in [
        "'a -> 'a",
        "('a list * int) -> 'a",
        "'a pid -> 'a",
        "(unit -> 'a) -> 'a pid",
        "(unit -> 'a list) -> 'a",
    ] {
        NativeType::parse(signature)
            .unwrap()
            .check_result_variables()
            .unwrap();
    }
    for signature in [
        "unit -> 'a",
        "'a -> 'b",
        "('a -> unit) -> 'a",
        "(('a -> unit) * int) -> 'a",
    ] {
        assert!(
            NativeType::parse(signature)
                .unwrap()
                .check_result_variables()
                .is_err(),
            "{signature}"
        );
    }
}
