fn main() {
    #[cfg(feature = "host")]
    {
        println!("cargo:rerun-if-changed=Cargo.toml");
        println!("cargo:rerun-if-changed=src");
        let hash = hiko_common::provider_source_hash(".".as_ref()).unwrap();
        println!("cargo:rustc-env=FIXTURE_SOURCE={hash}");
    }
}
