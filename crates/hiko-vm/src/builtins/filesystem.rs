use super::*;
use std::sync::Arc;

pub(crate) fn entries() -> &'static [(&'static str, BuiltinFn)] {
    &[
        ("read_file", read_file as BuiltinFn),
        ("read_file_bytes", read_file_bytes),
        ("write_file", write_file),
        ("file_exists", file_exists),
        ("list_dir", list_dir),
        ("remove_file", remove_file),
        ("create_dir", create_dir),
        ("is_dir", is_dir),
        ("is_file", is_file),
        ("glob", glob),
        ("walk_dir", walk_dir),
    ]
}

fn string_arg(args: &[Value], heap: &Heap, name: &str) -> Result<Arc<str>, String> {
    match args.first() {
        Some(Value::Heap(r)) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::String(s) => Ok(s.clone()),
            _ => Err(format!("{name}: expected String")),
        },
        _ => Err(format!("{name}: expected String")),
    }
}

/// A path or name from the OS as text; one that is not valid UTF-8 is an
/// error, never replaced.
fn os_text(builtin: &str, text: impl Into<std::ffi::OsString>) -> Result<String, String> {
    text.into()
        .into_string()
        .map_err(|text| format!("{builtin}: {text:?} is not valid UTF-8"))
}

fn cap_io<T>(
    builtin: &str,
    path: &str,
    heap: &Heap,
    f: impl Fn(&cap_std::fs::Dir, &std::path::Path) -> std::io::Result<T>,
) -> Result<T, String> {
    let candidates = heap
        .cap_candidates_for(builtin, path)
        .map_err(|e| format!("{builtin}: {e}"))?;
    let mut last_err = None;
    for candidate in candidates {
        match f(&candidate.dir, &candidate.relative_path) {
            Ok(value) => return Ok(value),
            Err(err) => last_err = Some(err),
        }
    }
    Err(format!(
        "{builtin}: {}",
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "no allowed folder matched".into())
    ))
}

fn cap_read_limited(
    builtin: &str,
    path: &str,
    heap: &Heap,
    max_bytes: crate::io_limits::ReadLimit,
) -> Result<(Vec<u8>, u64), String> {
    let candidates = heap
        .cap_candidates_for(builtin, path)
        .map_err(|e| format!("{builtin}: {e}"))?;
    let mut last_err = None;
    for candidate in candidates {
        match crate::heap::open_for_read(&candidate.dir, &candidate.relative_path) {
            Ok(file) => match crate::io_backend::read_to_bytes_limited(file, max_bytes, builtin) {
                Ok(value) => return Ok(value),
                Err(err) => last_err = Some(std::io::Error::other(err)),
            },
            Err(err) => last_err = Some(err),
        }
    }
    Err(format!(
        "{builtin}: {}",
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "no allowed folder matched".into())
    ))
}

fn cap_read_to_string_limited(
    builtin: &str,
    path: &str,
    heap: &Heap,
    max_bytes: crate::io_limits::ReadLimit,
) -> Result<(String, u64), String> {
    let (bytes, io_bytes) = cap_read_limited(builtin, path, heap, max_bytes)?;
    let text = String::from_utf8(bytes).map_err(|e| format!("{builtin}: {e}"))?;
    Ok((text, io_bytes))
}

pub(super) fn read_file(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let path = string_arg(args, heap, "read_file")?;
    let max_bytes = heap.file_read_limit();
    let (contents, io_bytes) = if heap.has_cap_fs_policy() {
        cap_read_to_string_limited("read_file", &path, heap, max_bytes)?
    } else {
        let file = std::fs::File::open(&*path).map_err(|e| format!("read_file: {e}"))?;
        crate::io_backend::read_to_string_limited(file, max_bytes, "read_file")?
    };
    heap.charge_io_bytes(io_bytes)
        .map_err(|e| format!("read_file: {e}"))?;
    heap_alloc(heap, HeapObject::String(contents.into()))
}

pub(super) fn read_file_bytes(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let path = string_arg(args, heap, "read_file_bytes")?;
    let max_bytes = heap.file_read_limit();
    let (contents, io_bytes) = if heap.has_cap_fs_policy() {
        cap_read_limited("read_file_bytes", &path, heap, max_bytes)?
    } else {
        let file = std::fs::File::open(&*path).map_err(|e| format!("read_file_bytes: {e}"))?;
        crate::io_backend::read_to_bytes_limited(file, max_bytes, "read_file_bytes")?
    };
    heap.charge_io_bytes(io_bytes)
        .map_err(|e| format!("read_file_bytes: {e}"))?;
    heap_alloc(heap, HeapObject::Bytes(contents.into()))
}

pub(super) fn write_file(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let (v0, v1) = match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::Tuple(t) => (t[0], t[1]),
            _ => return Err("write_file: expected (String, String)".into()),
        },
        _ => return Err("write_file: expected (String, String)".into()),
    };
    let path = match v0 {
        Value::Heap(r) => match heap.get(r).map_err(|e| e.to_string())? {
            HeapObject::String(s) => s.to_string(),
            _ => return Err("write_file: expected String".into()),
        },
        _ => return Err("write_file: expected String".into()),
    };
    let contents = match v1 {
        Value::Heap(r) => match heap.get(r).map_err(|e| e.to_string())? {
            HeapObject::String(s) => s.to_string(),
            _ => return Err("write_file: expected String".into()),
        },
        _ => return Err("write_file: expected String".into()),
    };
    heap.charge_io_bytes(contents.len() as u64)
        .map_err(|e| format!("write_file: {e}"))?;
    if heap.has_cap_fs_policy() {
        cap_io("write_file", &path, heap, |dir, path| {
            dir.write(path, &contents)
        })?;
    } else {
        std::fs::write(&path, &contents).map_err(|e| format!("write_file: {e}"))?;
    }
    Ok(Value::Unit)
}

pub(super) fn file_exists(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let path = string_arg(args, heap, "file_exists")?;
    if heap.has_cap_fs_policy() {
        let candidates = heap
            .cap_candidates_for("file_exists", &path)
            .map_err(|e| format!("file_exists: {e}"))?;
        Ok(Value::Bool(candidates.iter().any(|candidate| {
            candidate.dir.exists(&candidate.relative_path)
        })))
    } else {
        Ok(Value::Bool(std::path::Path::new(&*path).exists()))
    }
}

pub(super) fn list_dir(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let path = string_arg(args, heap, "list_dir")?;
    let mut read_dir = if heap.has_cap_fs_policy() {
        cap_io("list_dir", &path, heap, |dir, path| dir.read_dir(path))?
    } else {
        cap_std::fs::Dir::open_ambient_dir(".", cap_std::ambient_authority())
            .and_then(|dir| dir.read_dir(&*path))
            .map_err(|e| format!("list_dir: {e}"))?
    };
    let mut entries = Vec::new();
    for entry in &mut read_dir {
        let entry = entry.map_err(|e| format!("list_dir: {e}"))?;
        let text = os_text("list_dir", entry.file_name())?;
        heap.charge_io_bytes(text.len() as u64)
            .map_err(|e| format!("list_dir: {e}"))?;
        entries.push(heap_alloc(heap, HeapObject::String(text.into()))?);
    }
    alloc_list(heap, entries)
}

pub(super) fn remove_file(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let path = string_arg(args, heap, "remove_file")?;
    if heap.has_cap_fs_policy() {
        cap_io("remove_file", &path, heap, |dir, path| {
            dir.remove_file(path)
        })?;
    } else {
        std::fs::remove_file(&*path).map_err(|e| format!("remove_file: {e}"))?;
    }
    Ok(Value::Unit)
}

pub(super) fn create_dir(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let path = string_arg(args, heap, "create_dir")?;
    if heap.has_cap_fs_policy() {
        cap_io("create_dir", &path, heap, |dir, path| {
            dir.create_dir_all(path)
        })?;
    } else {
        std::fs::create_dir_all(&*path).map_err(|e| format!("create_dir: {e}"))?;
    }
    Ok(Value::Unit)
}

pub(super) fn is_dir(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let path = string_arg(args, heap, "is_dir")?;
    if heap.has_cap_fs_policy() {
        let candidates = heap
            .cap_candidates_for("is_dir", &path)
            .map_err(|e| format!("is_dir: {e}"))?;
        Ok(Value::Bool(candidates.iter().any(|candidate| {
            candidate.dir.is_dir(&candidate.relative_path)
        })))
    } else {
        Ok(Value::Bool(std::path::Path::new(&*path).is_dir()))
    }
}

pub(super) fn is_file(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let path = string_arg(args, heap, "is_file")?;
    if heap.has_cap_fs_policy() {
        let candidates = heap
            .cap_candidates_for("is_file", &path)
            .map_err(|e| format!("is_file: {e}"))?;
        Ok(Value::Bool(candidates.iter().any(|candidate| {
            candidate.dir.is_file(&candidate.relative_path)
        })))
    } else {
        Ok(Value::Bool(std::path::Path::new(&*path).is_file()))
    }
}

pub(super) fn glob(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let pattern = match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::String(s) => s.to_string(),
            _ => return Err("glob: expected String".into()),
        },
        _ => return Err("glob: expected String".into()),
    };
    let mut seen = std::collections::BTreeSet::new();
    let mut paths = Vec::new();

    if heap.has_cap_fs_policy() {
        fn collect_cap_paths(
            root: &std::path::Path,
            cap_dir: &cap_std::fs::Dir,
            dir: &std::path::Path,
            visited: &mut std::collections::HashSet<std::path::PathBuf>,
            out: &mut Vec<std::path::PathBuf>,
        ) -> Result<(), String> {
            if !visited.insert(dir.to_path_buf()) {
                return Ok(());
            }
            let mut entries = cap_dir
                .read_dir(dir)
                .map_err(|e| format!("glob: {e}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("glob: {e}"))?;
            entries.sort_by_key(|entry| entry.file_name());

            for entry in entries {
                let name = entry.file_name();
                let child = dir.join(&name);
                let file_type = entry.file_type().map_err(|e| format!("glob: {e}"))?;
                if file_type.is_symlink() {
                    let target = std::fs::canonicalize(root.join(&child))
                        .map_err(|e| format!("glob: {e}"))?;
                    let relative_target = target.strip_prefix(root).map_err(|_| {
                        "glob: path contains symlink outside allowed root".to_string()
                    })?;
                    out.push(target.clone());
                    if target.is_dir() {
                        let relative_target = if relative_target.as_os_str().is_empty() {
                            std::path::Path::new(".")
                        } else {
                            relative_target
                        };
                        collect_cap_paths(root, cap_dir, relative_target, visited, out)?;
                    }
                } else {
                    let display_child = child.strip_prefix(".").unwrap_or(&child);
                    let absolute = root.join(display_child);
                    out.push(absolute.clone());
                    if file_type.is_dir() {
                        collect_cap_paths(root, cap_dir, &child, visited, out)?;
                    }
                }
            }
            Ok(())
        }

        if !std::path::Path::new(&pattern).is_absolute() {
            crate::heap::validate_cap_relative_path(&pattern).map_err(|e| format!("glob: {e}"))?;
        }
        let candidates = heap
            .cap_candidates_for("glob", ".")
            .map_err(|e| format!("glob: {e}"))?;
        if std::path::Path::new(&pattern).is_absolute()
            && !candidates
                .iter()
                .any(|candidate| std::path::Path::new(&pattern).starts_with(&candidate.root))
        {
            return Err(format!(
                "glob: path '{pattern}' is outside allowed root/folders"
            ));
        }
        for candidate in candidates {
            let pattern_text = if std::path::Path::new(&pattern).is_absolute() {
                pattern.clone()
            } else {
                os_text("glob", candidate.root.join(&pattern))?
            };
            let pattern = glob::Pattern::new(&pattern_text).map_err(|e| format!("glob: {e}"))?;
            let mut all_paths = Vec::new();
            let mut visited = std::collections::HashSet::new();
            collect_cap_paths(
                &candidate.root,
                &candidate.dir,
                &candidate.relative_path,
                &mut visited,
                &mut all_paths,
            )?;
            for path in all_paths {
                // Lossy text only decides the match; a selected path that is
                // not UTF-8 is an error, not a result.
                if !pattern.matches(&path.to_string_lossy()) {
                    continue;
                }
                let text = os_text("glob", path)?;
                if seen.insert(text.clone()) {
                    heap.charge_io_bytes(text.len() as u64)
                        .map_err(|e| format!("glob: {e}"))?;
                    paths.push(heap_alloc(heap, HeapObject::String(text.into()))?);
                }
            }
        }
        return alloc_list(heap, paths);
    }

    // Without a filesystem policy the pattern is used as given.
    for entry in glob::glob(&pattern).map_err(|e| format!("glob: {e}"))? {
        let path = entry.map_err(|e| format!("glob: {e}"))?;
        let text = os_text("glob", path)?;
        if seen.insert(text.clone()) {
            heap.charge_io_bytes(text.len() as u64)
                .map_err(|e| format!("glob: {e}"))?;
            paths.push(heap_alloc(heap, HeapObject::String(text.into()))?);
        }
    }
    alloc_list(heap, paths)
}

pub(super) fn walk_dir(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let dir = match &args[0] {
        Value::Heap(r) => match heap.get(*r).map_err(|e| e.to_string())? {
            HeapObject::String(s) => s.to_string(),
            _ => return Err("walk_dir: expected String".into()),
        },
        _ => return Err("walk_dir: expected String".into()),
    };
    let mut files = Vec::new();
    if heap.has_cap_fs_policy() {
        fn walk_cap(
            root: &std::path::Path,
            cap_dir: &cap_std::fs::Dir,
            dir: &std::path::Path,
            visited: &mut std::collections::HashSet<std::path::PathBuf>,
            out: &mut Vec<String>,
        ) -> Result<(), String> {
            if !visited.insert(dir.to_path_buf()) {
                return Ok(());
            }

            let mut entries = cap_dir
                .read_dir(dir)
                .map_err(|e| format!("walk_dir: {e}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("walk_dir: {e}"))?;
            entries.sort_by_key(|entry| entry.file_name());

            for entry in entries {
                let name = entry.file_name();
                let child = dir.join(&name);
                let file_type = entry.file_type().map_err(|e| format!("walk_dir: {e}"))?;
                if file_type.is_symlink() {
                    let target = std::fs::canonicalize(root.join(&child))
                        .map_err(|e| format!("walk_dir: {e}"))?;
                    let relative_target = target.strip_prefix(root).map_err(|_| {
                        "walk_dir: path contains symlink outside allowed root".to_string()
                    })?;
                    if target.is_dir() {
                        let relative_target = if relative_target.as_os_str().is_empty() {
                            std::path::Path::new(".")
                        } else {
                            relative_target
                        };
                        walk_cap(root, cap_dir, relative_target, visited, out)?;
                    } else if target.is_file() {
                        out.push(os_text("walk_dir", target)?);
                    }
                } else if file_type.is_dir() {
                    walk_cap(root, cap_dir, &child, visited, out)?;
                } else if file_type.is_file() {
                    let display_child = child.strip_prefix(".").unwrap_or(&child);
                    out.push(os_text("walk_dir", root.join(display_child))?);
                }
            }
            Ok(())
        }

        let candidates = heap
            .cap_candidates_for("walk_dir", &dir)
            .map_err(|e| format!("walk_dir: {e}"))?;
        let mut seen = std::collections::BTreeSet::new();
        for candidate in candidates {
            let mut candidate_files = Vec::new();
            let mut visited = std::collections::HashSet::new();
            walk_cap(
                &candidate.root,
                &candidate.dir,
                &candidate.relative_path,
                &mut visited,
                &mut candidate_files,
            )?;
            for file in candidate_files {
                if seen.insert(file.clone()) {
                    files.push(file);
                }
            }
        }
    } else {
        let checked_dir = heap
            .check_fs_path_for("walk_dir", &dir)
            .map_err(|e| format!("walk_dir: {e}"))?;
        fn walk(
            dir: &std::path::Path,
            heap: &Heap,
            visited: &mut std::collections::HashSet<std::path::PathBuf>,
            out: &mut Vec<String>,
        ) -> Result<(), String> {
            let canonical_dir = std::fs::canonicalize(dir).map_err(|e| format!("walk_dir: {e}"))?;
            if !visited.insert(canonical_dir) {
                return Ok(());
            }

            let mut entries = std::fs::read_dir(dir)
                .map_err(|e| format!("walk_dir: {e}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("walk_dir: {e}"))?;
            entries.sort_by_key(|entry| entry.path());

            for entry in entries {
                let entry_path = os_text("walk_dir", entry.path())?;
                let checked_path = heap
                    .check_fs_path_for("walk_dir", &entry_path)
                    .map_err(|e| format!("walk_dir: {e}"))?;
                if checked_path.is_dir() {
                    walk(&checked_path, heap, visited, out)?;
                } else if checked_path.is_file() {
                    out.push(os_text("walk_dir", checked_path)?);
                }
            }
            Ok(())
        }
        let mut visited = std::collections::HashSet::new();
        walk(&checked_dir, heap, &mut visited, &mut files)?;
    }
    let mut values = Vec::with_capacity(files.len());
    for f in files {
        heap.charge_io_bytes(f.len() as u64)
            .map_err(|e| format!("walk_dir: {e}"))?;
        values.push(heap_alloc(heap, HeapObject::String(f.into()))?);
    }
    alloc_list(heap, values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file(prefix: &str, contents: &str) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time before epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("hiko-{prefix}-{nanos}.txt"));
        std::fs::write(&path, contents).expect("write temp file");
        path.to_string_lossy().to_string()
    }

    fn string_value(heap: &mut Heap, text: &str) -> Value {
        Value::Heap(
            heap.alloc(HeapObject::String(text.into()))
                .expect("allocate string"),
        )
    }

    /// Linux only: macOS (APFS) refuses file names that are not UTF-8.
    #[cfg(target_os = "linux")]
    #[test]
    fn listings_reject_names_that_are_not_utf8() {
        use std::os::unix::ffi::OsStrExt;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time before epoch")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("hiko-non-utf8-{nanos}"));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        std::fs::write(dir.join(std::ffi::OsStr::from_bytes(b"bad\xff")), "")
            .expect("write file with a non-UTF-8 name");
        let dir = dir.to_str().expect("temp dir is UTF-8").to_owned();

        // Without a policy, list_dir only reads below the working directory;
        // both modes decode entry names on the same line.
        let cases: [(&str, BuiltinFn, &str, bool); 4] = [
            ("walk_dir", walk_dir, &dir, false),
            ("list_dir", list_dir, ".", true),
            ("walk_dir", walk_dir, ".", true),
            ("glob", glob, "*", true),
        ];
        for (builtin, f, path, policy) in cases {
            let mut heap = Heap::new();
            if policy {
                heap.set_fs_root(dir.clone());
            }
            let arg = string_value(&mut heap, path);
            let err = f(&[arg], &mut heap).unwrap_err();
            assert!(
                err.starts_with(&format!("{builtin}: "))
                    && err.ends_with(r#"bad\xFF" is not valid UTF-8"#),
                "{builtin} (policy: {policy}): {err}"
            );
        }
        // A glob that does not select the name ignores it.
        let mut heap = Heap::new();
        heap.set_fs_root(dir.clone());
        let arg = string_value(&mut heap, "*.txt");
        assert!(glob(&[arg], &mut heap).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn read_file_respects_io_byte_limit_before_allocating_result() {
        let path = temp_file("read-file-limit", "abcd");
        let mut heap = Heap::new();
        heap.set_max_io_bytes(3);
        let path_value = string_value(&mut heap, &path);
        let result = read_file(&[path_value], &mut heap);
        let _ = std::fs::remove_file(path);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .contains("result exceeds max_io_bytes (3 bytes)")
        );
    }

    #[test]
    fn read_file_bytes_respects_io_byte_limit_before_allocating_result() {
        let path = temp_file("read-file-bytes-limit", "abcd");
        let mut heap = Heap::new();
        heap.set_max_io_bytes(3);
        let path_value = string_value(&mut heap, &path);
        let result = read_file_bytes(&[path_value], &mut heap);
        let _ = std::fs::remove_file(path);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .contains("result exceeds max_io_bytes (3 bytes)")
        );
    }

    /// The `O_RESOLVE_BENEATH` fast path must allow and refuse exactly what
    /// cap-std does: symlinks and `..` that stay inside are followed, and
    /// anything that leaves the directory fails.
    #[cfg(target_os = "macos")]
    #[test]
    fn test_resolve_beneath_matches_cap_std() {
        use std::os::unix::fs::symlink;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time before epoch")
            .as_nanos();
        let base = std::env::temp_dir().join(format!("hiko-beneath-{nanos}"));
        let root = base.join("root");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(base.join("outside.txt"), "out").unwrap();
        std::fs::write(root.join("inside.txt"), "in").unwrap();
        symlink("inside.txt", root.join("link_in")).unwrap();
        symlink("sub/../inside.txt", root.join("link_in_dotdot")).unwrap();
        symlink("..", root.join("sub/up")).unwrap();
        symlink("../outside.txt", root.join("link_out")).unwrap();
        symlink(base.join("outside.txt"), root.join("link_abs_out")).unwrap();
        symlink(root.join("inside.txt"), root.join("link_abs_in")).unwrap();
        symlink("../..", root.join("sub/upup")).unwrap();
        let dir = cap_std::fs::Dir::open_ambient_dir(&root, cap_std::ambient_authority()).unwrap();
        assert!(
            crate::heap::beneath::supported(&dir),
            "macOS 15 enforces O_RESOLVE_BENEATH"
        );

        let cases = [
            ("inside.txt", true),
            ("link_in", true),
            ("link_in_dotdot", true),
            ("sub/../inside.txt", true),
            ("sub/up/inside.txt", true),
            ("link_out", false),
            ("link_abs_out", false),
            ("link_abs_in", false),
            ("../outside.txt", false),
            ("sub/../../outside.txt", false),
            ("sub/upup/outside.txt", false),
            ("/etc/hosts", false),
        ];
        for (path, allowed) in cases {
            let path = std::path::Path::new(path);
            assert_eq!(
                crate::heap::beneath::open_read(&dir, path).is_some(),
                allowed,
                "O_RESOLVE_BENEATH, {path:?}"
            );
            assert_eq!(dir.open(path).is_ok(), allowed, "cap-std, {path:?}");
            assert_eq!(
                crate::heap::open_for_read(&dir, path).is_ok(),
                allowed,
                "{path:?}"
            );
        }
        // Both open a directory, and reading it fails.
        let sub = std::path::Path::new("sub");
        assert!(dir.open(sub).is_ok());
        let mut file = crate::heap::beneath::open_read(&dir, sub).unwrap();
        assert!(std::io::Read::read_to_end(&mut file, &mut Vec::new()).is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
