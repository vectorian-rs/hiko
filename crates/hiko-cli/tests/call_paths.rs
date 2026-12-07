//! Checks the call-path corpus in `tests/calls`; `HIKO_BLESS=1` rewrites it.
//! See docs/architecture/call-paths.md.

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

#[test]
fn call_paths_match_the_corpus() {
    let failures: Vec<String> = corpus()
        .iter()
        .filter_map(|file| {
            let actual = hiko(&["disasm", "--calls", &file.to_string_lossy()]);
            check(&file.with_extension("calls"), &actual)
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `probe` output without its `allocs` fields.
fn work(text: &str) -> String {
    text.lines()
        .map(|line| {
            let fields: Vec<&str> = line
                .split(' ')
                .filter(|f| !f.starts_with("allocs"))
                .collect();
            fields.join(" ") + "\n"
        })
        .collect()
}

/// Work and allocations are the same on the stack and register VMs, so both
/// builds share the expected files. Allocations need `heap-metrics`; without
/// it only work is compared, and nothing is blessed.
#[test]
fn probe_costs_match_the_corpus() {
    let failures: Vec<String> = corpus()
        .iter()
        .filter_map(|file| {
            let output = hiko(&[
                "probe",
                "--config",
                "hiko.toml",
                "--policy",
                "benchmark",
                &file.to_string_lossy(),
            ]);
            // The first line names the file.
            let (_, costs) = output.split_once('\n').unwrap();
            let expected = file.with_extension("probe");
            if cfg!(feature = "heap-metrics") {
                return check(&expected, costs);
            }
            let wanted = work(&std::fs::read_to_string(&expected).unwrap_or_default());
            let actual = work(costs);
            (wanted != actual).then(|| {
                format!(
                    "{} work differs; rerun with HIKO_BLESS=1 and --features heap-metrics if the change is intended\n--- expected\n{wanted}--- actual\n{actual}",
                    expected.display()
                )
            })
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
