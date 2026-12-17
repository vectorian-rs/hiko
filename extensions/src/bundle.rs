use hiko_compile::package::{
    ModuleCatalog, ModuleSources, PackageDefinition, PackageOwner, PinnedSource,
};
use std::collections::BTreeMap;

// The distribution verifies local sources at build time and uses the same
// single-package catalog with embedded sources at runtime.
pub fn catalog(
    owner: PackageOwner,
    hashes: BTreeMap<String, String>,
    source: PinnedSource,
) -> ModuleCatalog {
    ModuleCatalog::new(vec![PackageDefinition {
        owner,
        dependencies: Default::default(),
        sources: ModuleSources::Pinned { hashes, source },
    }])
    .expect("valid bundled Std")
}
