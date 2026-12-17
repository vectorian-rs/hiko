use std::process::Command;

#[test]
fn core_has_no_providers_even_with_all_features() {
    let out = Command::new(env!("CARGO_BIN_EXE_hiko-cli"))
        .args(["modules", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap(),
        serde_json::json!({"scope":"compiled", "modules":[]})
    );
}
