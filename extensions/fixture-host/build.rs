fn main() {
    println!("cargo:rerun-if-changed=../fixture");
    let dir = std::fs::canonicalize("../fixture").unwrap();
    println!("cargo:rustc-env=FIXTURE_DIR={}", dir.display());
    let hash = hiko_common::provider_source_hash(&dir).unwrap();
    println!("cargo:rustc-env=FIXTURE_SOURCE={hash}");
}
