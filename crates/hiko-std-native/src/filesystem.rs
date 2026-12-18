//! Filesystem operations on authorized directories or ambient paths.
use crate::io::{ReadLimit, TextRead, classify_ambient, read_text_from};
use hiko_builtin_meta::FilesystemError;
use hiko_builtin_meta::FilesystemError as Error;
use std::{io, path::PathBuf, sync::Arc};

#[cfg(target_os = "macos")]
mod beneath;
mod glob;
mod walk;

pub use glob::visit_glob;
pub use walk::{walk_ambient, walk_rooted};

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
        assert_eq!(super::glob::glob_scope(share), (share, ""));
    }
}
