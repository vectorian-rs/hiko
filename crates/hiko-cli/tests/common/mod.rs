use std::{fs, path::Path};

/// Pin the requested real Std modules in a private, offline project cache.
pub fn write_project(root: &Path, modules: &[&str], source: &str, policy: &str) {
    fs::write(root.join("hiko.toml"), "[defaults]\npolicy = \"test\"\nlib_cache = \"cache\"\n[policies.test]\npath = \"policy.toml\"\n[registries.test]\nurl = \"http://127.0.0.1:9\"\n[dependencies]\nStd = { version = \"0.1.0\", registry = \"test\" }\n").unwrap();
    fs::write(root.join("main.hml"), source).unwrap();
    fs::write(root.join("policy.toml"), policy).unwrap();
    let base = "http://127.0.0.1:9/Std-v0.1.0";
    let mut lock = format!(
        "schema_version = 1\n[packages.Std]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = {base:?}\n[packages.Std.modules]\n"
    );
    for module in modules {
        let module_source = fs::read(format!(
            "{}/../../libraries/Std-v0.1.0/modules/{module}.hml",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let hash = hiko_common::blake3_hex(&module_source);
        lock.push_str(&format!("{module} = \"blake3:{hash}\"\n"));
        let cache = hiko_compile::compiler::module_cache_path(
            &root.join("cache"),
            &format!("{base}/modules/{module}.hml"),
            &hash,
        );
        fs::create_dir_all(cache.parent().unwrap()).unwrap();
        fs::write(cache, module_source).unwrap();
    }
    fs::write(root.join("hiko.lock.toml"), lock).unwrap();
}
