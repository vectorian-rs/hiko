//! The call-path corpus: for each `tests/calls/<name>.hml`, the output of
//! `hiko disasm --calls` must match `<name>.calls`, and in `heap-metrics`
//! builds the allocations from `hiko probe` must match `<name>.allocs`.
//! `HIKO_BLESS=1` rewrites the expected files instead of comparing.
//! `bun scripts/call-paths.ts` renders them into docs/architecture/call-paths.md.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn corpus() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(repo_root().join("tests/calls"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "hml"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "tests/calls has no .hml files");
    files
}

fn hiko(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_hiko-cli"))
        .args(args)
        .current_dir(repo_root())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "hiko {args:?} failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// Compare `actual` with the file at `expected`, or write it when blessing.
fn check(expected: &Path, actual: &str) -> Option<String> {
    if std::env::var_os("HIKO_BLESS").is_some() {
        std::fs::write(expected, actual).unwrap();
        return None;
    }
    let wanted = std::fs::read_to_string(expected).unwrap_or_default();
    (wanted != actual).then(|| {
        format!(
            "{} differs; rerun with HIKO_BLESS=1 if the change is intended\n--- expected\n{wanted}--- actual\n{actual}",
            expected.display()
        )
    })
}

fn relative(path: &Path) -> String {
    path.strip_prefix(repo_root())
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

#[test]
fn call_paths_match_the_corpus() {
    let failures: Vec<String> = corpus()
        .iter()
        .filter_map(|file| {
            let actual = hiko(&["disasm", "--calls", &relative(file)]);
            check(&file.with_extension("calls"), &actual)
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Allocations do not depend on the VM, so stack and register builds share
/// the expected files. VM work does, so it is not checked here.
#[cfg(feature = "heap-metrics")]
#[test]
fn probe_allocations_match_the_corpus() {
    let failures: Vec<String> = corpus()
        .iter()
        .filter_map(|file| {
            let output = hiko(&[
                "probe",
                "--config",
                "hiko.toml",
                "--policy",
                "benchmark",
                &relative(file),
            ]);
            let allocs: String = output
                .lines()
                .filter(|line| line.starts_with("size=") || line.starts_with("growth "))
                .map(|line| {
                    let kept: Vec<&str> = line
                        .split(' ')
                        .filter(|field| !field.starts_with("work"))
                        .collect();
                    format!("{}\n", kept.join(" "))
                })
                .collect();
            check(&file.with_extension("allocs"), &allocs)
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
