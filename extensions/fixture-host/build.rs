fn main() {
    println!("cargo:rerun-if-changed=../fixture");
    let hash = hiko_common::provider_source_hash("../fixture".as_ref()).unwrap();
    println!("cargo:rustc-env=FIXTURE_SOURCE={hash}");
}
