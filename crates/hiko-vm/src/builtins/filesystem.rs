use super::extract_string_arg as string_arg;
use super::*;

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

use hiko_builtin_meta::{FilesystemError as Error, FilesystemIoKind as Kind};
#[cfg(test)]
use hiko_std_native::filesystem::visit_ambient_glob;
use hiko_std_native::filesystem::{
    self, Failure, Operation, ambient, open_beneath, os_text, rooted,
};
use hiko_std_native::io::{ReadFailure, read_counted, read_text_file, stream_output};
use std::{io, path::Path};

fn debit(heap: &mut Heap, failure: ReadFailure) -> String {
    // Preserve the more specific read-limit diagnostic.
    let _ = heap.charge_transferred_bytes(failure.io_bytes);
    failure.message
}
fn deliver(heap: &mut Heap, result: Operation<Value>) -> Result<Value, String> {
    let outcome = match result {
        Ok(value) => Ok(value),
        Err(Failure::Ordinary(e)) => Err(e),
        Err(Failure::Terminal(msg)) => return Err(msg),
    };
    crate::outcome::alloc(heap, outcome)
}
fn candidates(heap: &Heap, name: &str, path: &str) -> Operation<Vec<crate::heap::CapFsCandidate>> {
    Ok(heap
        .cap_candidates_for(name, path)
        .map_err(|e| format!("{name}: {e}"))?)
}
fn check_preopens(heap: &Heap, name: &str) -> Operation<()> {
    if let Some(err) = heap.preopen_error(name) {
        return Err(Failure::Terminal(format!(
            "{name}: cannot preopen allowed folder: {err}"
        )));
    }
    Ok(())
}
fn lookup<T>(
    heap: &Heap,
    name: &str,
    path: &str,
    open: impl Fn(&cap_std::fs::Dir, &Path) -> io::Result<T>,
) -> Operation<T> {
    let dirs = candidates(heap, name, path)?;
    match open_beneath(name, &dirs, open)? {
        Ok(value) => Ok(value),
        Err(error) => {
            if error == Error::Io(Kind::NotFound) {
                check_preopens(heap, name)?;
            }
            Err(Failure::Ordinary(error))
        }
    }
}

/// `string -> (string, Filesystem.error) Result.result`. The same read as
/// the async path; the bytes read are charged before the outcome, so an
/// exhausted budget stops the script even when the text is invalid.
pub(super) fn read_file(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let path = string_arg(args, heap, "read_file")?;
    let max_bytes = heap.file_read_limit().into();
    let (text, io_bytes) = if heap.has_cap_fs_policy() {
        let candidates = heap
            .cap_candidates_for("read_file", &path)
            .map_err(|e| format!("read_file: {e}"))?;
        filesystem::read_text_in(&candidates, heap.preopen_error("read_file"), max_bytes)
    } else {
        read_text_file(&path, max_bytes)
    }
    .map_err(|failure| debit(heap, failure))?;
    heap.charge_transferred_bytes(io_bytes)
        .map_err(|e| format!("read_file: {e}"))?;
    let text = match text {
        Ok(text) => Ok(heap_alloc(heap, HeapObject::String(text.into()))?),
        Err(error) => Err(error),
    };
    crate::outcome::alloc(heap, text)
}

pub(super) fn read_file_bytes(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let path = string_arg(args, heap, "read_file_bytes")?;
    let name = "read_file_bytes";
    let result = (|| {
        let file = if heap.has_cap_fs_policy() {
            lookup(heap, name, &path, crate::heap::open_for_read)?.into_std()
        } else {
            std::fs::File::open(&*path).map_err(ambient(name))?
        };
        let (bytes, count) = read_counted(file, heap.file_read_limit().into(), name)
            .map_err(|failure| debit(heap, failure))?;
        heap.charge_transferred_bytes(count)
            .map_err(|e| format!("{name}: {e}"))?;
        Ok(heap_alloc(
            heap,
            HeapObject::Bytes(bytes.map_err(ambient(name))?.into()),
        )?)
    })();
    deliver(heap, result)
}

pub(super) fn write_file(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let Some(Value::Heap(r)) = args.first() else {
        return Err("write_file: expected pair".into());
    };
    let HeapObject::Tuple(pair) = heap.get(*r).map_err(|e| e.to_string())? else {
        return Err("write_file: expected pair".into());
    };
    let [path, text] = pair.as_slice() else {
        return Err("write_file: expected pair".into());
    };
    let path = string_arg(&[*path], heap, "write_file")?;
    let text = string_arg(&[*text], heap, "write_file")?;
    let name = "write_file";
    heap.charge_io_bytes(text.len() as u64)
        .map_err(|e| format!("{name}: {e}"))?;
    let file = if heap.has_cap_fs_policy() {
        lookup(heap, name, &path, |dir, path| dir.create(path)).map(|f| f.into_std())
    } else {
        std::fs::File::create(&*path).map_err(ambient(name))
    };
    finish_write(heap, file, &text)
}

fn finish_write(
    heap: &mut Heap,
    file: Operation<impl io::Write>,
    text: &str,
) -> Result<Value, String> {
    let result = match file {
        Err(e) => {
            heap.release_unwritten(text.len() as u64);
            Err(e)
        }
        Ok(file) => match stream_output(file, text) {
            Ok(()) => Ok(Value::Unit),
            Err((written, error)) => {
                heap.release_unwritten((text.len() - written) as u64);
                Err(ambient("write_file")(error))
            }
        },
    };
    deliver(heap, result)
}

fn predicate_results(results: impl Iterator<Item = Operation<bool>>) -> Operation<bool> {
    let mut first = None;
    for result in results {
        match result {
            Ok(true) => return Ok(true),
            Ok(false) | Err(Failure::Ordinary(Error::Io(Kind::NotFound))) => {}
            Err(Failure::Ordinary(error)) => {
                first.get_or_insert(error);
            }
            Err(e) => return Err(e),
        }
    }
    match first {
        None => Ok(false),
        Some(err) => Err(Failure::Ordinary(err)),
    }
}
fn predicate(
    args: &[Value],
    heap: &mut Heap,
    name: &str,
    test: fn(bool, bool) -> bool,
) -> Result<Value, String> {
    let path = string_arg(args, heap, name)?;
    let result = if heap.has_cap_fs_policy() {
        let dirs = heap
            .cap_candidates_for(name, &path)
            .map_err(|e| format!("{name}: {e}"))?;
        predicate_results(
            dirs.iter()
                .map(|c| {
                    c.dir
                        .metadata(&c.relative_path)
                        .map(|m| test(m.is_dir(), m.is_file()))
                        .map_err(rooted(name))
                })
                .chain(std::iter::once_with(|| {
                    check_preopens(heap, name).map(|()| false)
                })),
        )
    } else {
        predicate_results(std::iter::once(
            std::fs::metadata(&*path)
                .map(|m| test(m.is_dir(), m.is_file()))
                .map_err(ambient(name)),
        ))
    };
    deliver(heap, result.map(Value::Bool))
}
pub(super) fn file_exists(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    predicate(args, heap, "file_exists", |_, _| true)
}
pub(super) fn is_dir(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    predicate(args, heap, "is_dir", |dir, _| dir)
}
pub(super) fn is_file(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    predicate(args, heap, "is_file", |_, file| file)
}

pub(super) fn list_dir(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let name = "list_dir";
    let path = string_arg(args, heap, name)?;
    let result = (|| {
        let mut entries = Vec::new();
        let dir = if heap.has_cap_fs_policy() {
            lookup(heap, name, &path, |dir, path| dir.read_dir(path))?
        } else {
            // Even without configured folders, list_dir is scoped to cwd.
            cap_std::fs::Dir::open_ambient_dir(".", cap_std::ambient_authority())
                .map_err(ambient(name))?
                .read_dir(&*path)
                .map_err(rooted(name))?
        };
        for entry in dir {
            let raw = entry.map_err(rooted(name))?.file_name();
            heap.charge_io_bytes(raw.as_encoded_bytes().len() as u64)
                .map_err(|e| format!("{name}: {e}"))?;
            entries.push(heap_alloc(heap, HeapObject::String(os_text(raw)?.into()))?);
        }
        Ok(alloc_list(heap, entries)?)
    })();
    deliver(heap, result)
}

pub(super) fn remove_file(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let name = "remove_file";
    let path = string_arg(args, heap, name)?;
    let result = if heap.has_cap_fs_policy() {
        lookup(heap, name, &path, |dir, path| dir.remove_file(path))
    } else {
        std::fs::remove_file(&*path).map_err(ambient(name))
    };
    deliver(heap, result.map(|()| Value::Unit))
}
pub(super) fn create_dir(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let name = "create_dir";
    let path = string_arg(args, heap, name)?;
    let result = if heap.has_cap_fs_policy() {
        // create_dir_all may already have changed the tree: never retry it.
        let dirs = heap
            .cap_candidates_for(name, &path)
            .map_err(|e| format!("{name}: {e}"))?;
        let first = dirs.first().ok_or("create_dir: no allowed folders")?;
        first
            .dir
            .create_dir_all(&first.relative_path)
            .map_err(rooted(name))
    } else {
        std::fs::create_dir_all(&*path).map_err(ambient(name))
    };
    deliver(heap, result.map(|()| Value::Unit))
}

fn path_value(heap: &mut Heap, name: &str, path: std::path::PathBuf) -> Operation<Value> {
    heap.charge_io_bytes(path.as_os_str().as_encoded_bytes().len() as u64)
        .map_err(|e| format!("{name}: {e}"))?;
    Ok(heap_alloc(heap, HeapObject::String(os_text(path)?.into()))?)
}

fn path_list(heap: &mut Heap, name: &str, paths: Vec<std::path::PathBuf>) -> Operation<Value> {
    let mut values = Vec::with_capacity(paths.len());
    for path in paths {
        values.push(path_value(heap, name, path)?);
    }
    Ok(alloc_list(heap, values)?)
}

fn glob_paths(heap: &mut Heap, pattern: &str) -> Operation<Value> {
    let roots = if heap.has_cap_fs_policy() {
        let absolute = Path::new(pattern).is_absolute();
        if !absolute {
            crate::heap::validate_cap_relative_path(pattern).map_err(|e| format!("glob: {e}"))?;
        }
        let dirs = candidates(heap, "glob", ".")?;
        if absolute && !dirs.iter().any(|c| Path::new(pattern).starts_with(&c.root)) {
            return Err(format!("glob: path '{pattern}' is outside allowed root/folders").into());
        }
        check_preopens(heap, "glob")?;
        Some(dirs)
    } else {
        None
    };
    let mut values = Vec::new();
    filesystem::visit_glob(pattern, roots.as_deref(), |path| {
        values.push(path_value(heap, "glob", path)?);
        Ok(())
    })?;
    Ok(alloc_list(heap, values)?)
}

pub(super) fn glob(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let pattern = string_arg(args, heap, "glob")?;
    let result = glob_paths(heap, &pattern);
    deliver(heap, result)
}

fn walk_paths(heap: &mut Heap, dir: &str) -> Operation<Value> {
    let roots = if heap.has_cap_fs_policy() {
        let dirs = candidates(heap, "walk_dir", dir)?;
        check_preopens(heap, "walk_dir")?;
        Some(dirs)
    } else {
        None
    };
    let files = filesystem::walk(dir, roots.as_deref())?;
    path_list(heap, "walk_dir", files)
}

pub(super) fn walk_dir(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let path = string_arg(args, heap, "walk_dir")?;
    let result = walk_paths(heap, &path);
    deliver(heap, result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn predicate_requires_all_negatives_and_stops_at_first_true_or_denial() {
        let miss = || Err(Failure::Ordinary(Error::Io(Kind::NotFound)));
        let failed = || Err(Failure::Ordinary(Error::Io(Kind::Interrupted)));
        let denial = || Err(rooted("predicate")(io::ErrorKind::PermissionDenied.into()));
        assert!(!predicate_results([miss(), Ok(false)].into_iter()).unwrap());
        assert!(predicate_results([failed(), Ok(true), denial()].into_iter()).unwrap());
        assert!(matches!(
            predicate_results([failed(), miss(), Ok(false)].into_iter()),
            Err(Failure::Ordinary(Error::Io(Kind::Interrupted)))
        ));
        assert!(matches!(
            predicate_results([failed(), denial(), Ok(true)].into_iter()),
            Err(Failure::Terminal(_))
        ));
    }

    #[test]
    fn partial_file_write_and_flush_charge_only_emitted_bytes() {
        struct Prefix(usize);
        impl io::Write for Prefix {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                if self.0 == 0 {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                Ok(std::mem::take(&mut self.0).min(bytes.len()))
            }
            fn flush(&mut self) -> io::Result<()> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
        }
        for count in 0..=3 {
            let mut heap = Heap::new();
            heap.set_max_io_bytes(10);
            heap.charge_io_bytes(3).unwrap();
            let result = finish_write(&mut heap, Ok(Prefix(count)), "abc").unwrap();
            super::super::test_helpers::failure(result, &heap, 0);
            assert_eq!(heap.remaining_io_bytes(), Some(10 - count as u64));
        }
    }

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

    fn ambient_glob(pattern: &str) -> Operation<Vec<std::path::PathBuf>> {
        let mut paths = Vec::new();
        visit_ambient_glob(pattern, |path| {
            paths.push(path);
            Ok(())
        })?;
        Ok(paths)
    }

    #[cfg(unix)]
    fn assert_spellings(actual: &[std::path::PathBuf], expected: &[std::path::PathBuf]) {
        assert!(
            actual
                .iter()
                .map(|p| p.as_os_str())
                .eq(expected.iter().map(|p| p.as_os_str())),
            "{actual:?} != {expected:?}"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn ambient_glob_lists_visible_names_without_child_lookup() {
        use std::os::unix::fs::PermissionsExt;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = Path::new("target").join(format!("hiko-list-only-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        let leaf = dir.join("leaf");
        std::fs::write(&leaf, "").unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o400)).unwrap();
        let results = ["*", ".", "..", ".*"].map(|suffix| {
            let pattern = format!("{}/{suffix}", dir.display());
            (
                ambient_glob(&pattern),
                glob::glob(&pattern).unwrap().collect::<Result<Vec<_>, _>>(),
            )
        });
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        for (result, expected) in results {
            assert_spellings(&result.unwrap(), &expected.unwrap());
        }
    }

    #[test]
    #[cfg(unix)]
    fn ambient_glob_root_order_and_walk_dangling_child() {
        let base = temp_file("glob-roots", "");
        std::fs::remove_file(&base).unwrap();
        let first = Path::new(&base).join("one");
        let second = Path::new(&base).join("two");
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir(&second).unwrap();
        std::fs::write(first.join("a"), "file").unwrap();
        std::os::unix::fs::symlink("../one/a", second.join("escape")).unwrap();
        let mut heap = Heap::new();
        let dirs = vec![first.display().to_string(), second.display().to_string()];
        heap.set_fs_builtin_folders([("glob".into(), dirs)].into());
        heap.set_max_io_bytes(0);
        assert!(
            matches!(glob_paths(&mut heap,"*"),Err(Failure::Terminal(msg)) if msg.contains("io limit exceeded"))
        );
        std::os::unix::fs::symlink("missing", first.join("dangling")).unwrap();
        std::os::unix::fs::symlink("a/child", first.join("not-dir")).unwrap();
        let mut heap = Heap::new();
        walk_paths(&mut heap, first.to_str().unwrap()).unwrap();
        assert_eq!(
            heap.io_bytes_used(),
            first.join("a").as_os_str().len() as u64
        );
        assert!(walk_paths(&mut heap, first.join("dangling").to_str().unwrap()).is_err());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn ambient_glob_stops_at_the_first_unadmitted_match() {
        let mut heap = Heap::new();
        heap.set_max_io_bytes(0);
        let mut visited = 0;
        let result = visit_ambient_glob("src/*.rs", |path| {
            visited += 1;
            path_value(&mut heap, "glob", path).map(|_| ())
        });
        assert!(matches!(result, Err(Failure::Terminal(msg)) if msg.contains("io limit exceeded")));
        assert_eq!(visited, 1);
    }

    #[cfg(windows)]
    #[test]
    fn ambient_glob_skips_verbatim_unc_but_accepts_canonical_drives() {
        let unc = r"\\?\UNC\server\share\*.txt";
        assert!(ambient_glob(unc).unwrap().is_empty());
        assert!(matches!(
            ambient_glob(r"\\?\UNC\server\share\["),
            Err(Failure::Ordinary(Error::InvalidPattern))
        ));
        let file = std::fs::canonicalize("Cargo.toml").unwrap();
        if matches!(file.components().next(), Some(std::path::Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::VerbatimDisk(_)))
        {
            assert_eq!(ambient_glob(file.to_str().unwrap()).unwrap(), [file]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn ambient_glob_deduplicates_only_identical_spellings() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = Path::new("target").join(format!("hiko-spelling-{nanos}"));
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("a/b/file"), "").unwrap();
        let pattern = format!("{}/**/*/./**/*", root.display());
        let expected: Vec<_> = glob::glob(&pattern)
            .unwrap()
            .map(|p| p.unwrap().into_os_string().into_string().unwrap())
            .collect();
        assert_eq!(expected.iter().filter(|p| p.ends_with("/file")).count(), 2);
        let mut heap = Heap::new();
        let paths = glob_paths(&mut heap, &pattern).unwrap();
        let actual: Vec<_> = super::super::support::collect_list(&heap, paths)
            .unwrap()
            .into_iter()
            .map(|p| string_arg(&[p], &heap, "glob").unwrap().to_string())
            .collect();
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn ambient_glob_preserves_relative_spelling() {
        for pattern in [
            "./Cargo.*",
            "././Cargo.toml",
            ".//Cargo.toml",
            "././/Cargo.*",
            "./src/*.rs",
            ".?",
            "./.?",
            ".*/Cargo.toml",
            ".*/Cargo.*",
        ] {
            let expected = glob::glob(pattern)
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(expected.is_empty(), pattern.contains("//"), "{pattern}");
            let actual = ambient_glob(pattern).unwrap();
            assert!(
                actual
                    .iter()
                    .map(|p| p.as_os_str())
                    .eq(expected.iter().map(|p| p.as_os_str())),
                "{pattern}: {actual:?} != {expected:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn ambient_glob_preserves_native_selection_and_directory_aliases() {
        use std::os::unix::fs::symlink;
        let root = std::path::PathBuf::from(temp_file("glob", ""));
        std::fs::remove_file(&root).unwrap();
        std::fs::create_dir_all(root.join("sub/deep")).unwrap();
        std::fs::write(root.join("file.txt"), "").unwrap();
        std::fs::write(root.join("sub/deep/nested.txt"), "").unwrap();
        symlink("sub", root.join("alias")).unwrap();
        symlink("missing", root.join("dangling")).unwrap();
        symlink("loop", root.join("loop")).unwrap();
        let root_only = glob::glob("//").unwrap().next().unwrap().unwrap();
        assert_eq!(
            ambient_glob("//").unwrap()[0].as_os_str(),
            root_only.as_os_str()
        );
        for suffix in [
            "*",
            "*/",
            "*/.",
            "*/leaf",
            "./*.txt",
            "*/./*",
            "dangling",
            ".?",
            ".*",
            "**/.*",
            "**",
            "**/*",
            "**/*.txt",
            "**/**/nested.txt",
            "sub/*/../deep/*",
        ] {
            let pattern = format!("{}/{suffix}", root.display());
            let expected = glob::glob(&pattern)
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            let actual = ambient_glob(&pattern).unwrap();
            assert!(
                actual
                    .iter()
                    .map(|p| p.as_os_str())
                    .eq(expected.iter().map(|p| p.as_os_str())),
                "{suffix}: {actual:?} != {expected:?}"
            );
        }
        // A resolvable ancestor alias is not a self-referential link.
        // Use one branch so the comparison stays linear in the OS link limit.
        let cycle = root.join("cycle");
        std::fs::create_dir(&cycle).unwrap();
        std::fs::write(cycle.join("leaf"), "").unwrap();
        let long_leaf = "y".repeat(250);
        std::fs::write(cycle.join(&long_leaf), "").unwrap();
        for alias in ["back", &"x".repeat(220)] {
            symlink(".", cycle.join(alias)).unwrap();
            for suffix in ["**", "**/leaf", "**/*"] {
                let pattern = format!("{}/{suffix}", cycle.display());
                let expected = glob::glob(&pattern)
                    .unwrap()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                let first = cycle.join(alias);
                assert!(expected.contains(&if suffix == "**" {
                    first
                } else {
                    first.join("leaf")
                }));
                let actual = ambient_glob(&pattern).unwrap();
                assert_spellings(&actual, &expected);
            }
            let pattern = format!("{}/**/*/{long_leaf}", cycle.display());
            let expected = glob::glob(&pattern)
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert!(!expected.is_empty());
            assert_spellings(&ambient_glob(&pattern).unwrap(), &expected);
            std::fs::remove_file(cycle.join(alias)).unwrap();
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn list_dir_without_configured_folders_still_refuses_parent() {
        let mut heap = Heap::new();
        let arg = string_value(&mut heap, "..");
        let refusal = list_dir(&[arg], &mut heap).unwrap_err();
        assert!(refusal.starts_with("list_dir:"), "{refusal}");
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
        let dir = std::path::Path::new("target").join(format!("hiko-non-utf8-{nanos}"));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        std::fs::write(dir.join(std::ffi::OsStr::from_bytes(b"bad\xff")), "")
            .expect("write file with a non-UTF-8 name");
        let dir = dir.to_str().expect("temp dir is UTF-8").to_owned();

        let pattern = format!("{dir}/*");
        let cases: [(&str, BuiltinFn, &str, bool); 6] = [
            ("list_dir", list_dir, &dir, false),
            ("glob", glob, &pattern, false),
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
            let value = f(&[arg], &mut heap).unwrap_or_else(|e| panic!("{builtin}: {e}"));
            assert!(super::super::test_helpers::failure(value, &heap, 2).is_empty());
        }
        // A glob that does not select the name ignores it.
        let mut heap = Heap::new();
        heap.set_fs_root(dir.clone());
        let arg = string_value(&mut heap, "*.txt");
        let outcome = glob(&[arg], &mut heap).unwrap();
        super::super::test_helpers::success(outcome, &heap);
        let arg = string_value(&mut heap, "good*");
        let outcome = glob(&[arg], &mut heap).unwrap();
        super::super::test_helpers::success(outcome, &heap);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn read_file_respects_io_byte_limit_before_allocating_result() {
        let path = temp_file("read-file-limit", "abcd");
        let mut heap = Heap::new();
        heap.set_max_io_bytes(3);
        let path_value = string_value(&mut heap, &path);
        let result = read_file(&[path_value], &mut heap);
        assert_eq!(heap.remaining_io_bytes(), Some(0));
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
        assert_eq!(heap.remaining_io_bytes(), Some(0));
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
