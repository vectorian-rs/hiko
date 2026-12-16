// AWS imports Std.Result. Embed only its locked package; Std has no dependencies.
#[cfg(feature = "ext-aws")]
fn main() {
    use hiko_compile::package::{
        ModuleCatalog, ModuleSources, PackageDefinition, PackageOwner, PinnedSource,
    };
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
    let owner = PackageOwner::locked("Std", version, url);
    let pins = std["modules"].as_table().unwrap();
    let root = PathBuf::from(format!("../libraries/Std-v{version}"));
    println!("cargo:rerun-if-changed={}", root.join("modules").display());
    let catalog = ModuleCatalog::new(vec![PackageDefinition {
        owner: owner.clone(),
        dependencies: Default::default(),
        sources: ModuleSources::Pinned {
            hashes: pins
                .iter()
                .map(|(name, hash)| (name.clone(), hash.as_str().unwrap().to_owned()))
                .collect(),
            source: PinnedSource::Local(root),
        },
    }])
    .expect("valid local Std");
    let mut modules = Vec::new();
    for (name, pin) in pins {
        let module = catalog
            .resolve(Some(&owner), &format!("Std.{name}"))
            .unwrap();
        let source = module
            .read_source()
            .expect("verified local Std")
            .into_owned();
        modules.push((name, pin.as_str().unwrap(), source));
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
