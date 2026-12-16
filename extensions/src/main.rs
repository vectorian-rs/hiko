fn main() {
    #[cfg(feature = "ext-aws")]
    let bundled = Some(std_catalog as fn() -> _);
    #[cfg(not(feature = "ext-aws"))]
    let bundled = None;
    static PROVIDERS: &[hiko_cli::Provider] = &[
        #[cfg(feature = "ext-aws")]
        hiko_cli::provider!(
            "hiko-ext-aws",
            "extensions/hiko-ext-aws",
            hiko_ext_aws::AWS,
            hiko_ext_aws::validate_config,
            env!("AWS_SOURCE")
        ),
        #[cfg(feature = "ext-github")]
        hiko_cli::provider!(
            "hiko-ext-github",
            "extensions/hiko-ext-github",
            hiko_ext_github::GITHUB,
            hiko_ext_github::validate_config,
            env!("GITHUB_SOURCE")
        ),
    ];
    hiko_cli::run(
        PROVIDERS,
        bundled,
        hiko_cli::NativeHost::Trusted {
            max_live_calls: 32,
            max_calls: 100_000,
        },
    );
}

#[cfg(feature = "ext-aws")]
fn std_catalog() -> std::sync::Arc<hiko_compile::package::ModuleCatalog> {
    use std::sync::{Arc, LazyLock};
    static STD: LazyLock<Arc<hiko_compile::package::ModuleCatalog>> =
        LazyLock::new(|| Arc::new(load_std()));
    STD.clone()
}

#[cfg(feature = "ext-aws")]
fn load_std() -> hiko_compile::package::ModuleCatalog {
    use hiko_compile::package::{
        ModuleCatalog, ModuleSources, PackageDefinition, PackageOwner, PinnedSource,
    };
    let (version, url, modules) = include!(concat!(env!("OUT_DIR"), "/std.rs"));
    let mut hashes = std::collections::BTreeMap::new();
    let mut sources = std::collections::BTreeMap::new();
    for (name, hash, source) in modules {
        hashes.insert(name.to_owned(), hash.to_owned());
        sources.insert(name.to_owned(), source.to_owned());
    }
    ModuleCatalog::new(vec![PackageDefinition {
        owner: PackageOwner::locked("Std", version, url),
        dependencies: Default::default(),
        sources: ModuleSources::Pinned {
            hashes,
            source: PinnedSource::Embedded(sources),
        },
    }])
    .expect("valid bundled Std")
}
