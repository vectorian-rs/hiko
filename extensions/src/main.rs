fn main() {
    #[cfg(any(feature = "ext-aws", feature = "ext-github"))]
    let bundled = Some(load_std as fn() -> _);
    #[cfg(not(any(feature = "ext-aws", feature = "ext-github")))]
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

#[cfg(any(feature = "ext-aws", feature = "ext-github"))]
mod bundle;

#[cfg(any(feature = "ext-aws", feature = "ext-github"))]
fn load_std() -> hiko_compile::package::ModuleCatalog {
    use hiko_compile::package::{PackageOwner, PinnedSource};
    let (version, url, modules) = include!(concat!(env!("OUT_DIR"), "/std.rs"));
    let (hashes, sources) = modules
        .into_iter()
        .map(|(name, hash, source)| {
            (
                (name.to_owned(), hash.to_owned()),
                (name.to_owned(), source.to_owned()),
            )
        })
        .unzip();
    bundle::catalog(
        PackageOwner::locked("Std", version, url),
        hashes,
        PinnedSource::Embedded(sources),
    )
}
