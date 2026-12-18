use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process,
};

use hiko_syntax::format::{FormatError, format_source};

use crate::{args::FmtOptions, diagnostics::DiagCtx};

pub(super) fn fmt_files(options: &FmtOptions) {
    let mut had_error = false;
    let mut needs_formatting = false;

    let paths = resolve_fmt_paths(options).unwrap_or_else(|message| {
        eprintln!("error: {message}");
        process::exit(1);
    });

    for path in &paths {
        let display_path = path.display().to_string();
        let source = fs::read_to_string(path).unwrap_or_else(|error| {
            eprintln!("error: cannot read {display_path}: {error}");
            process::exit(1);
        });
        let ctx = DiagCtx::new(&display_path, source.clone());
        let formatted = match format_source(&source, 0) {
            Ok(formatted) => formatted,
            Err(error) => {
                let (message, span) = match error {
                    FormatError::Lex(error) => (error.message, Some(error.span)),
                    FormatError::Parse(error) => (error.message, Some(error.span)),
                    FormatError::UnsupportedComment { message, span } => (message, Some(span)),
                };
                ctx.error(&message, span);
                had_error = true;
                continue;
            }
        };

        if formatted == source {
            continue;
        }

        if options.check {
            println!("{display_path}");
            needs_formatting = true;
            continue;
        }

        fs::write(path, formatted).unwrap_or_else(|error| {
            eprintln!("error: cannot write {display_path}: {error}");
            process::exit(1);
        });
        println!("formatted {display_path}");
    }

    if had_error || (options.check && needs_formatting) {
        process::exit(1);
    }
}

fn resolve_fmt_paths(options: &FmtOptions) -> Result<Vec<PathBuf>, String> {
    let mut seen = BTreeSet::new();
    let mut resolved = Vec::new();

    for raw_path in &options.paths {
        collect_fmt_path(
            &PathBuf::from(raw_path),
            options.recurse,
            &mut seen,
            &mut resolved,
        )?;
    }

    Ok(resolved)
}

fn collect_fmt_path(
    path: &Path,
    recurse: bool,
    seen: &mut BTreeSet<PathBuf>,
    resolved: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let metadata =
        fs::metadata(path).map_err(|error| format!("cannot access {}: {error}", path.display()))?;

    if metadata.is_file() {
        push_unique_path(path, seen, resolved);
        return Ok(());
    }

    if !metadata.is_dir() {
        return Err(format!(
            "{} is not a regular file or directory",
            path.display()
        ));
    }

    if !recurse {
        return Err(format!(
            "{} is a directory; pass --recurse to format directories",
            path.display()
        ));
    }

    let mut entries = fs::read_dir(path)
        .map_err(|error| format!("cannot read directory {}: {error}", path.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("cannot read directory {}: {error}", path.display()))?;
    entries.sort_by_key(|entry| entry.path());

    // `DirEntry::metadata` does not follow symlinks, so symlinked files and
    // directories below an explicit argument are skipped rather than followed.
    for entry in entries {
        let entry_path = entry.path();
        let entry_metadata = entry
            .metadata()
            .map_err(|error| format!("cannot access {}: {error}", entry_path.display()))?;
        if entry_metadata.is_dir() {
            collect_fmt_path(&entry_path, true, seen, resolved)?;
        } else if entry_metadata.is_file() && entry_path.extension().is_some_and(|ext| ext == "hml")
        {
            push_unique_path(&entry_path, seen, resolved);
        }
    }

    Ok(())
}

fn push_unique_path(path: &Path, seen: &mut BTreeSet<PathBuf>, resolved: &mut Vec<PathBuf>) {
    if seen.insert(path.to_path_buf()) {
        resolved.push(path.to_path_buf());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::temp_dir;

    #[test]
    fn resolve_fmt_paths_recurse_collects_hml_files() {
        let root = temp_dir("fmt-recurse");
        let subdir = root.join("sub");
        fs::create_dir_all(&subdir).unwrap();
        fs::write(root.join("one.hml"), "val x=1\n").unwrap();
        fs::write(root.join("skip.txt"), "hello\n").unwrap();
        fs::write(subdir.join("two.hml"), "val y=2\n").unwrap();

        let paths = super::resolve_fmt_paths(&FmtOptions {
            check: false,
            recurse: true,
            paths: vec![root.to_string_lossy().into_owned()],
        })
        .expect("directory resolution should succeed");

        let resolved: Vec<String> = paths
            .into_iter()
            .map(|path| {
                path.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(resolved, vec!["one.hml", "sub/two.hml"]);
    }

    #[cfg(unix)]
    #[test]
    fn resolve_fmt_paths_recurse_skips_symlinks() {
        use std::os::unix::fs::symlink;

        let outside = temp_dir("fmt-symlink-outside");
        fs::write(outside.join("outside.hml"), "val z=3\n").unwrap();
        let root = temp_dir("fmt-symlink-root");
        fs::write(root.join("inside.hml"), "val x=1\n").unwrap();
        symlink(outside.join("outside.hml"), root.join("linked.hml")).unwrap();
        symlink(&outside, root.join("linked-dir")).unwrap();
        symlink(&root, root.join("loop")).unwrap();

        let paths = super::resolve_fmt_paths(&FmtOptions {
            check: false,
            recurse: true,
            paths: vec![root.to_string_lossy().into_owned()],
        })
        .expect("directory resolution should succeed");

        assert_eq!(paths, vec![root.join("inside.hml")]);

        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(outside);
    }

    #[test]
    fn resolve_fmt_paths_rejects_directory_without_recurse() {
        let root = temp_dir("fmt-no-recurse");
        let error = super::resolve_fmt_paths(&FmtOptions {
            check: false,
            recurse: false,
            paths: vec![root.to_string_lossy().into_owned()],
        })
        .expect_err("directory input should require --recurse");
        assert!(error.contains("pass --recurse"));
    }
}
