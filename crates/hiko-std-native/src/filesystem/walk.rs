use super::{CapFsCandidate, Operation, ambient, rooted};
use std::{
    io,
    path::{Path, PathBuf},
};

// Preserve native path components through authorization and cycle detection.
// Both rooted enumerators visit entries in sorted, depth-first order.
pub(super) fn collect_rooted(
    name: &str,
    candidate: &CapFsCandidate,
    include_dirs: bool,
) -> Operation<Vec<std::path::PathBuf>> {
    let mut visited = std::collections::HashSet::new();
    let mut paths = Vec::new();
    let mut pending = vec![(candidate.relative_path.clone(), None)];
    while let Some((child, kind)) = pending.pop() {
        let relative = child.strip_prefix(".").unwrap_or(&child);
        let mut absolute = candidate.root.join(relative);
        let (dir, file) = match kind {
            None => (true, false),
            Some((is_dir, is_file, false)) => (is_dir, is_file),
            Some((_, _, true)) => {
                // Absolute links back into the root are supported. A failed
                // ambient resolution cannot prove containment, though: only
                // the capability can establish an ordinary missing target.
                absolute = match std::fs::canonicalize(&absolute) {
                    Ok(path) => path,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => candidate
                        .root
                        .join(candidate.dir.canonicalize(relative).map_err(rooted(name))?),
                    Err(e) => return Err(format!("{name}: {e}").into()),
                };
                let relative = absolute
                    .strip_prefix(&candidate.root)
                    .map_err(|_| format!("{name}: path contains symlink outside allowed root"))?;
                let target = candidate
                    .dir
                    .metadata(if relative.as_os_str().is_empty() {
                        Path::new(".")
                    } else {
                        relative
                    })
                    .map_err(rooted(name))?;
                (target.is_dir(), target.is_file())
            }
        };
        if kind.is_some() && (include_dirs || file) {
            paths.push(absolute.clone());
        }
        if !dir || !visited.insert(absolute.clone()) {
            continue;
        }
        let relative = absolute
            .strip_prefix(&candidate.root)
            .map_err(|_| format!("{name}: outside allowed root"))?;
        let relative = if relative.as_os_str().is_empty() {
            Path::new(".")
        } else {
            relative
        };
        let mut entries = candidate
            .dir
            .read_dir(relative)
            .map_err(rooted(name))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(rooted(name))?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries.into_iter().rev() {
            let ty = entry.file_type().map_err(rooted(name))?;
            pending.push((
                relative.join(entry.file_name()),
                Some((ty.is_dir(), ty.is_file(), ty.is_symlink())),
            ));
        }
    }
    Ok(paths)
}

pub fn walk_rooted(dirs: &[CapFsCandidate]) -> Operation<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut visited = std::collections::HashSet::new();
    for candidate in dirs {
        for path in collect_rooted("walk_dir", candidate, false)? {
            if visited.insert(path.clone()) {
                files.push(path);
            }
        }
    }
    Ok(files)
}

pub fn walk_ambient(dir: &str) -> Operation<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut visited = std::collections::HashSet::new();
    let mut pending = vec![PathBuf::from(dir)];
    while let Some(path) = pending.pop() {
        let metadata = match std::fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) && path != Path::new(dir)
                    && path.is_symlink() =>
            {
                continue;
            }
            Err(e) => return Err(ambient("walk_dir")(e)),
        };
        if !metadata.is_dir() && path != Path::new(dir) {
            if metadata.is_file() {
                files.push(path);
            }
            continue;
        }
        if !visited.insert(std::fs::canonicalize(&path).map_err(ambient("walk_dir"))?) {
            continue;
        }
        let mut entries = std::fs::read_dir(path)
            .map_err(ambient("walk_dir"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(ambient("walk_dir"))?;
        entries.sort_by_key(|e| e.path());
        pending.extend(entries.into_iter().rev().map(|e| e.path()));
    }
    Ok(files)
}
