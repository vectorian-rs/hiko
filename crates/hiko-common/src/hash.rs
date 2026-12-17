use std::{fs, io, path::Path};

/// Pin a local provider's manifest, source tree and optional build script.
/// Hosts keep all included files under src/ and trust the build environment
/// (including dependencies) separately. Reject links and special files.
pub fn provider_source_hash(root: &Path) -> io::Result<String> {
    fn add(hash: &mut blake3::Hasher, path: &Path) -> io::Result<()> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| io::Error::other("provider filename must be UTF-8"))?;
        let kind = path.symlink_metadata()?.file_type();
        hash.update(&(name.len() as u64).to_le_bytes())
            .update(name.as_bytes());
        if kind.is_file() {
            let bytes = fs::read(path)?;
            hash.update(b"F")
                .update(&(bytes.len() as u64).to_le_bytes())
                .update(&bytes);
        } else if kind.is_dir() {
            let mut children = fs::read_dir(path)?
                .map(|e| e.map(|e| e.path()))
                .collect::<io::Result<Vec<_>>>()?;
            children.sort();
            hash.update(b"D")
                .update(&(children.len() as u64).to_le_bytes());
            for child in children {
                add(hash, &child)?;
            }
        } else {
            return Err(io::Error::other(format!(
                "unsupported provider input: {}",
                path.display()
            )));
        }
        Ok(())
    }
    let mut hash = blake3::Hasher::new();
    add(&mut hash, &root.join("Cargo.toml"))?;
    add(&mut hash, &root.join("src"))?;
    let build = root.join("build.rs");
    if build.try_exists()? {
        add(&mut hash, &build)?;
    }
    Ok(hash.finalize().to_hex().to_string())
}

pub fn blake3_hex(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}
