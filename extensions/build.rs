// AWS imports Std.Result. Embed only its locked package; Std has no dependencies.
#[cfg(feature = "ext-aws")]
fn main() {
    use std::{env, fs, path::PathBuf};
    println!("cargo:rerun-if-changed=../hiko.lock.toml");
    let lock: toml::Table = fs::read_to_string("../hiko.lock.toml")
        .unwrap()
        .parse()
        .unwrap();
    let std = &lock["packages"]["Std"];
    assert!(
        std["dependencies"].as_array().unwrap().is_empty(),
        "review the new Std dependency closure before bundling"
    );
    let version = std["version"].as_str().unwrap();
    let url = std["base_url"].as_str().unwrap();
    let mut modules = Vec::new();
    for (name, pin) in std["modules"].as_table().unwrap() {
        let path = format!(
            "../libraries/Std-v{version}/modules/{}.hml",
            name.replace('.', "/")
        );
        println!("cargo:rerun-if-changed={path}");
        let source = fs::read_to_string(&path).unwrap();
        let pin = pin.as_str().unwrap();
        assert_eq!(
            format!("blake3:{}", blake3::hash(source.as_bytes())),
            pin,
            "{path}"
        );
        modules.push((name, pin, source));
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(
        out.join("std.rs"),
        format!("({version:?}, {url:?}, {modules:?})"),
    )
    .unwrap();
}

#[cfg(not(feature = "ext-aws"))]
fn main() {}
