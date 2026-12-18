use super::{CapFsCandidate, Error, Failure, Operation, ambient, os_text, walk::collect_rooted};
use std::{
    io,
    path::{Path, PathBuf},
};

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
pub(super) fn glob_scope(pattern: &str) -> (&str, &str) {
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
