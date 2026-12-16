fn main() {
    #[cfg(feature = "ext-aws")]
    let bundled = Some(load_std as fn() -> _);
    #[cfg(not(feature = "ext-aws"))]
    let bundled = None;
    static PROVIDERS: &[hiko_cli::Provider] = &[
        #[cfg(feature = "ext-aws")]
        hiko_cli::Provider::new(
            &hiko_ext_aws::AWS_EXPORT,
            "extensions/hiko-ext-aws",
            env!("AWS_SOURCE"),
        ),
        #[cfg(feature = "ext-github")]
        hiko_cli::Provider::new(
            &hiko_ext_github::GITHUB_EXPORT,
            "extensions/hiko-ext-github",
            env!("GITHUB_SOURCE"),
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
