// AWS imports Std.Result. Embed only its locked package; Std has no dependencies.
#[cfg(feature = "ext-aws")]
fn bundle_std() {
    use hiko_compile::package::{
        ModuleCatalog, ModuleSources, PackageDefinition, PackageOwner, PinnedSource,
    };
    use std::{env, fs, path::PathBuf};
    println!("cargo:rerun-if-changed=../hiko.lock.toml");
    let std = hiko_compile::compiler::locked_package("../hiko.lock.toml".as_ref(), "Std").unwrap();
    assert!(
        std.dependencies.is_empty(),
        "review the new Std dependency closure before bundling"
    );
    let version = &std.version;
    let url = &std.base_url;
    let owner = PackageOwner::locked("Std", version, url);
    let pins: std::collections::BTreeMap<_, _> = std.modules.into_iter().collect();
    let root = PathBuf::from(format!("../libraries/Std-v{version}"));
    println!("cargo:rerun-if-changed={}", root.join("modules").display());
    let catalog = ModuleCatalog::new(vec![PackageDefinition {
        owner: owner.clone(),
        dependencies: Default::default(),
        sources: ModuleSources::Pinned {
            hashes: pins.clone(),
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
        modules.push((name, pin, source));
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(
        out.join("std.rs"),
        format!("({version:?}, {url:?}, {modules:?})"),
    )
    .unwrap();
}

fn main() {
    for (enabled, dir, key) in [
        (cfg!(feature = "ext-aws"), "hiko-ext-aws", "AWS_SOURCE"),
        (
            cfg!(feature = "ext-github"),
            "hiko-ext-github",
            "GITHUB_SOURCE",
        ),
    ] {
        if enabled {
            println!("cargo:rerun-if-changed={dir}");
            let hash = hiko_common::provider_source_hash(dir.as_ref()).unwrap();
            println!("cargo:rustc-env={key}={hash}");
        }
    }
    #[cfg(feature = "ext-aws")]
    bundle_std();
}
