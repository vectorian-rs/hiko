//! Filesystem operations on authorized directories or ambient paths.
use crate::io::{ReadLimit, TextRead, classify_ambient, read_text_from};
use hiko_builtin_meta::FilesystemError;
use hiko_builtin_meta::FilesystemError as Error;
use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Debug)]
pub struct CapFsCandidate {
    pub root: PathBuf,
    pub dir: Arc<cap_std::fs::Dir>,
    pub relative_path: PathBuf,
}

/// Only an all-roots open miss can expose a saved preopen failure.
pub fn read_text_in(
    candidates: &[CapFsCandidate],
    preopen_error: Option<std::io::ErrorKind>,
    max_bytes: ReadLimit,
) -> TextRead {
    match open_beneath("read_file", candidates, preopen_error, open_for_read)? {
        Ok(file) => read_text_from(file, max_bytes),
        Err(error) => Ok((Err(error), 0)),
    }
}

/// Open `path` beneath `dir` for reading. Every file read through a
/// filesystem policy goes through here.
///
/// On macOS, cap-std checks each path component itself, with several
/// syscalls per component; that made reading a file through a filesystem
/// policy about four times slower than `std::fs::read`. macOS 15 can enforce
/// the same rule in the kernel with `O_RESOLVE_BENEATH`, in one `openat`, so
/// it is tried first. Any failure, including an escape, falls back to
/// cap-std, so errors are reported exactly as before.
pub fn open_for_read(
    dir: &cap_std::fs::Dir,
    path: &std::path::Path,
) -> std::io::Result<cap_std::fs::File> {
    #[cfg(target_os = "macos")]
    if let Some(file) = beneath::open_read(dir, path) {
        return Ok(file);
    }
    dir.open(path)
}

#[cfg(target_os = "macos")]
mod beneath {
    use rustix::fs::{Mode, OFlags, openat};
    use std::os::fd::AsFd;
    use std::path::Path;
    use std::sync::OnceLock;

    /// `O_RESOLVE_BENEATH` from `<sys/fcntl.h>`; rustix names it only for
    /// FreeBSD.
    const RESOLVE_BENEATH: OFlags = OFlags::from_bits_retain(0x0000_1000);

    /// Open `path` read-only, resolved by the kernel strictly beneath `dir`.
    /// `None` when the kernel does not enforce the flag or the open fails.
    pub fn open_read(dir: &cap_std::fs::Dir, path: &Path) -> Option<cap_std::fs::File> {
        if !supported(dir) {
            return None;
        }
        let fd = openat(
            dir.as_fd(),
            path,
            OFlags::RDONLY | OFlags::CLOEXEC | RESOLVE_BENEATH,
            Mode::empty(),
        )
        .ok()?;
        // Like cap-std's `open`, this also opens a directory; reading it
        // then fails.
        Some(cap_std::fs::File::from_std(std::fs::File::from(fd)))
    }

    /// Whether the kernel enforces `O_RESOLVE_BENEATH`: `..` must open
    /// without the flag and fail with it. A kernel that ignored the unknown
    /// flag would open it both times, and the fast path stays off. (macOS 15
    /// fails an escape with `EACCES`, although open(2) documents
    /// `ENOTCAPABLE`.)
    pub fn supported(dir: &cap_std::fs::Dir) -> bool {
        static SUPPORTED: OnceLock<bool> = OnceLock::new();
        *SUPPORTED.get_or_init(|| {
            let open_parent = |extra| {
                openat(
                    dir.as_fd(),
                    "..",
                    OFlags::RDONLY | OFlags::CLOEXEC | OFlags::DIRECTORY | extra,
                    Mode::empty(),
                )
            };
            open_parent(OFlags::empty()).is_ok() && open_parent(RESOLVE_BENEATH).is_err()
        })
    }
}

pub fn classify_rooted(builtin: &str, err: std::io::Error) -> Result<FilesystemError, String> {
    if matches!(
        err.kind(),
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::InvalidInput
    ) {
        return Err(format!("{builtin}: {err}"));
    }
    classify_ambient(builtin, err)
}

/// Run `open` beneath each allowed folder in order. Only a miss moves on to
/// the next folder. An all-roots miss exposes a saved preopen failure,
/// otherwise the path is `NotFound`. Under a
/// policy any other refusal may come from the sandbox, so it stops the
/// script, even when a later folder would open the path.
pub fn open_beneath<T>(
    builtin: &str,
    candidates: &[CapFsCandidate],
    preopen_error: Option<std::io::ErrorKind>,
    open: impl Fn(&cap_std::fs::Dir, &std::path::Path) -> std::io::Result<T>,
) -> Result<Result<T, FilesystemError>, String> {
    if candidates.is_empty() {
        return Err(format!("{builtin}: no allowed folder matched"));
    }
    for candidate in candidates {
        match open(&candidate.dir, &candidate.relative_path) {
            Ok(value) => return Ok(Ok(value)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Ok(Err(classify_rooted(builtin, err)?)),
        }
    }
    if let Some(err) = preopen_error {
        return Err(format!("{builtin}: cannot preopen allowed folder: {err}"));
    }
    Ok(Err(FilesystemError::Io(
        hiko_builtin_meta::FilesystemIoKind::NotFound,
    )))
}

// Keep terminal failures separate while walking nested directories. Only
// explicit operation boundaries may construct an ordinary filesystem error.
#[derive(Debug)]
pub enum Failure {
    Terminal(String),
    Ordinary(Error),
}
impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Terminal(message)
    }
}
pub type Operation<T> = Result<T, Failure>;

fn cause(classified: Result<Error, String>) -> Failure {
    match classified {
        Ok(e) => Failure::Ordinary(e),
        Err(e) => Failure::Terminal(e),
    }
}
pub fn rooted(name: &str) -> impl Fn(io::Error) -> Failure + '_ {
    move |e| cause(classify_rooted(name, e))
}
pub fn ambient(name: &str) -> impl Fn(io::Error) -> Failure + '_ {
    move |e| cause(classify_ambient(name, e))
}
pub fn os_text(text: impl Into<std::ffi::OsString>) -> Operation<String> {
    text.into()
        .into_string()
        .map_err(|_| Failure::Ordinary(Error::InvalidPathEncoding))
}
// Preserve native path components through authorization and cycle detection.
// Both rooted enumerators visit entries in sorted, depth-first order.
fn collect_rooted(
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

// Glob's Paths iterator silently skips non-Unicode names. Keep paths native
// instead. For an invalid name use byte symbols for *both* operands solely
// for selection (ASCII glob syntax is preserved). Never expose that alphabet.
fn matches_native(pattern: &glob::Pattern, path: &Path) -> bool {
    if let Some(text) = path.to_str() {
        return pattern.matches(text);
    }
    let symbols = |bytes: &[u8]| bytes.iter().copied().map(char::from).collect::<String>();
    glob::Pattern::new(&symbols(pattern.as_str().as_bytes()))
        .is_ok_and(|p| p.matches(&symbols(path.as_os_str().as_encoded_bytes())))
}

// Slice the original spelling, not a reconstructed root: a UNC share can
// have an implicit RootDir with no separator in the input.
fn glob_scope(pattern: &str) -> (&str, &str) {
    let prefix = match Path::new(pattern).components().next() {
        Some(std::path::Component::Prefix(p)) => p.as_os_str().len(),
        _ => 0,
    };
    let rooted = pattern[prefix..].starts_with(std::path::is_separator);
    pattern.split_at(prefix + usize::from(rooted))
}

#[derive(Clone, Copy)]
enum GlobSource {
    Literal,
    Entry(Option<std::fs::FileType>),
}

fn glob_link_limit(error: &io::Error) -> bool {
    #[cfg(unix)]
    return error.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error());
    #[cfg(windows)]
    return error.raw_os_error() == Some(1921); // ERROR_CANT_RESOLVE_FILENAME
    #[cfg(not(any(unix, windows)))]
    false
}

// Like glob::PathWrapper, trust enumerated names and non-link entry types.
// A name can be visible even when looking it up separately is forbidden.
fn glob_candidate(path: &Path, source: GlobSource, need_dir: bool) -> Operation<bool> {
    if let GlobSource::Entry(kind) = source {
        if !need_dir {
            return Ok(true);
        }
        if let Some(kind) = kind
            && !kind.is_symlink()
        {
            return Ok(kind.is_dir());
        }
    }
    let stat = if need_dir {
        std::fs::metadata(path)
    } else {
        std::fs::symlink_metadata(path)
    };
    match stat {
        Ok(m) => Ok(!need_dir || m.is_dir()),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(false)
        }
        // A recursive alias can reach the spelling or link limit before
        // descent. Never apply this exception to read_dir or policy errors.
        // A literal suffix can cross the same limit as an enumerated name.
        Err(e) if e.kind() == io::ErrorKind::InvalidFilename => Ok(false),
        Err(e)
            if need_dir
                && glob_link_limit(&e)
                && (matches!(source, GlobSource::Entry(_)) || path.is_symlink()) =>
        {
            Ok(false)
        }
        Err(e) => Err(ambient("glob")(e)),
    }
}

fn visit_ambient_glob(
    pattern: &str,
    mut emit: impl FnMut(std::path::PathBuf) -> Operation<()>,
) -> Operation<()> {
    use std::path::PathBuf;
    // glob 0.3.3 skips verbatim namespaces except canonical drive paths.
    #[cfg(windows)]
    if let Some(std::path::Component::Prefix(prefix)) = Path::new(pattern).components().next() {
        // Validate before skipping a namespace or splitting off its prefix.
        glob::Pattern::new(pattern).map_err(|_| Failure::Ordinary(Error::InvalidPattern))?;
        if prefix.kind().is_verbatim()
            && !matches!(prefix.kind(), std::path::Prefix::VerbatimDisk(_))
        {
            return Ok(());
        }
    }
    let (scope, rest) = glob_scope(pattern);
    // Only the starting scope defaults to the current directory. A later
    // empty literal (e.g. .//file) must undergo the normal metadata check.
    let prefix = PathBuf::from(if scope.is_empty() { "." } else { scope });
    let mut parts = Vec::new();
    for text in rest.split_terminator(std::path::is_separator) {
        if text == "**"
            && parts
                .last()
                .is_some_and(|p: &glob::Pattern| p.as_str() == "**")
        {
            continue;
        }
        parts.push(glob::Pattern::new(text).map_err(|_| Failure::Ordinary(Error::InvalidPattern))?);
    }
    // Like glob::Paths, resolve each complete spelling through the OS. An
    // ancestor symlink can still yield matches until the link limit is hit.
    let mut pending = vec![(prefix, 0, false, GlobSource::Literal)];
    while let Some((path, index, descendant, source)) = pending.pop() {
        let dir = path.as_path();
        let need_dir = index < parts.len() || pattern.ends_with(std::path::is_separator);
        if !glob_candidate(dir, source, need_dir)? {
            continue;
        }
        let Some(part) = parts.get(index) else {
            if !pattern.is_empty() {
                emit(path)?;
            }
            continue;
        };
        // A literal or synthesized . is an implicit scope only when it
        // stands alone. Keep interior dots in the returned spelling.
        let base = if dir == Path::new(".") {
            Path::new("")
        } else {
            dir
        };
        let recursive = part.as_str() == "**";
        let next = index + usize::from(recursive);
        if recursive {
            // A trailing ** selects descendant directories, not its prefix.
            if index + 1 == parts.len() && descendant {
                emit(path.clone())?;
            }
        } else if !part.as_str().contains(['*', '?', '[']) {
            pending.push((
                base.join(part.as_str()),
                index + 1,
                false,
                if matches!(part.as_str(), "." | "..") {
                    GlobSource::Entry(None)
                } else {
                    GlobSource::Literal
                },
            ));
            continue;
        }
        let names_only =
            !recursive && index + 1 == parts.len() && !pattern.ends_with(std::path::is_separator);
        let mut children = std::fs::read_dir(dir)
            .map_err(ambient("glob"))?
            .map(|entry| {
                entry.map(|e| {
                    (
                        e.file_name(),
                        GlobSource::Entry(if names_only { None } else { e.file_type().ok() }),
                    )
                })
            })
            .collect::<io::Result<Vec<_>>>()
            .map_err(ambient("glob"))?;
        children.sort_by(|a, b| a.0.cmp(&b.0));
        for (child, source) in children.into_iter().rev() {
            // ** also tries the following component on the same entry,
            // before descending. It never synthesizes dot entries itself.
            if recursive {
                pending.push((base.join(&child), index, true, source));
            }
            if parts
                .get(next)
                .is_some_and(|p| matches_native(p, Path::new(&child)))
            {
                pending.push((base.join(child), next + 1, false, source));
            }
        }
        // glob::Paths visits .. and . before ordinary matches. Only a
        // leading literal dot can select these entries omitted by read_dir.
        if part.as_str().starts_with('.') {
            for special in [".", ".."] {
                if part.matches(special) {
                    pending.push((dir.join(special), index + 1, false, GlobSource::Entry(None)));
                }
            }
        }
    }
    Ok(())
}

/// Emit once per exact spelling. Refusal stops emission and skips later roots.
/// Rooted traversal collects the current root before offering any paths.
pub fn visit_glob(
    pattern: &str,
    roots: Option<&[CapFsCandidate]>,
    mut accept: impl FnMut(PathBuf) -> Operation<()>,
) -> Operation<()> {
    let mut seen = std::collections::BTreeSet::new();
    let mut emit = |path: PathBuf| -> Operation<()> {
        if seen.insert(path.as_os_str().to_owned()) {
            accept(path)?;
        }
        Ok(())
    };
    if let Some(dirs) = roots {
        for candidate in dirs {
            let text = os_text(candidate.root.join(pattern))?;
            let matcher =
                glob::Pattern::new(&text).map_err(|_| Failure::Ordinary(Error::InvalidPattern))?;
            for path in collect_rooted("glob", candidate, true)? {
                if matches_native(&matcher, &path) {
                    emit(path)?;
                }
            }
        }
    } else {
        visit_ambient_glob(pattern, emit)?;
    }
    Ok(())
}

pub fn walk(dir: &str, roots: Option<&[CapFsCandidate]>) -> Operation<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut visited = std::collections::HashSet::new();
    if let Some(dirs) = roots {
        for candidate in dirs {
            for path in collect_rooted("walk_dir", candidate, false)? {
                if visited.insert(path.clone()) {
                    files.push(path);
                }
            }
        }
    } else {
        let mut pending = vec![std::path::PathBuf::from(dir)];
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
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    /// The `O_RESOLVE_BENEATH` fast path must allow and refuse exactly what
    /// cap-std does: symlinks and `..` that stay inside are followed, and
    /// anything that leaves the directory fails.
    #[cfg(target_os = "macos")]
    #[test]
    fn test_resolve_beneath_matches_cap_std() {
        use std::os::unix::fs::symlink;
        use std::time::{SystemTime, UNIX_EPOCH};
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
            super::beneath::supported(&dir),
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
                super::beneath::open_read(&dir, path).is_some(),
                allowed,
                "O_RESOLVE_BENEATH, {path:?}"
            );
            assert_eq!(dir.open(path).is_ok(), allowed, "cap-std, {path:?}");
            assert_eq!(
                super::open_for_read(&dir, path).is_ok(),
                allowed,
                "{path:?}"
            );
        }
        // Both open a directory, and reading it fails.
        let sub = std::path::Path::new("sub");
        assert!(dir.open(sub).is_ok());
        let mut file = super::beneath::open_read(&dir, sub).unwrap();
        assert!(std::io::Read::read_to_end(&mut file, &mut Vec::new()).is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn ambient_glob_unc_scope_needs_no_trailing_separator() {
        let share = r"\\server\share";
        assert_eq!(super::glob_scope(share), (share, ""));
    }
}
