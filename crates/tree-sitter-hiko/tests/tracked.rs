//! Run the repository-dependent test via `bun scripts/test-syntax.ts`.
#[path = "../../hiko-syntax/tests/common/mod.rs"]
mod common;
#[path = "../../hiko-syntax/tests/common/format.rs"]
mod format;

use std::{path::Path, process::Command};
use tree_sitter::Parser;

fn editor() -> Parser {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_hiko::LANGUAGE.into())
        .unwrap();
    parser
}

fn parse(parser: &mut Parser, name: &str, phase: &str, source: &str) -> Result<(), String> {
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| format!("{name}: {phase}: parse cancelled"))?;
    let mut node = tree.root_node();
    if !node.has_error() {
        return Ok(());
    }
    while !node.is_error() && !node.is_missing() {
        let mut cursor = node.walk();
        node = node
            .children(&mut cursor)
            .find(|child| child.has_error())
            .unwrap();
    }
    let pos = node.start_position();
    Err(format!(
        "{name}: {phase} editor {}:{}: {}{} at bytes {:?}",
        pos.row + 1,
        pos.column + 1,
        if node.is_missing() { "missing " } else { "" },
        node.kind(),
        node.byte_range()
    ))
}

// A negative fixture must name its exact compiler diagnostic. No directory skips.
const INVALID: &[(&str, &str)] = &[];

fn check(
    parser: &mut Parser,
    name: &str,
    source: &str,
    expected: Option<&str>,
) -> Result<(), String> {
    let input = parse(parser, name, "input", source);
    let before = common::normalized_ast(source);
    if let Some(message) = expected {
        return match before {
            Err(e) if e == message && input.is_err() => Ok(()),
            Err(e) if e != message => Err(format!(
                "{name}: input compiler: expected {message}, got {e}"
            )),
            Err(_) => Err(format!(
                "{name}: input editor: unexpectedly accepted invalid fixture"
            )),
            Ok(_) => Err(format!(
                "{name}: input compiler: unexpectedly accepted invalid fixture"
            )),
        };
    }
    let before = before.map_err(|e| format!("{name}: input compiler: {e}"))?;
    let formatted = format::round_trip(source, &before).map_err(|e| format!("{name}: {e}"))?;
    let output = parse(parser, name, "formatted", &formatted);
    input.and(output)
}

#[test]
#[ignore = "requires a Git checkout; run bun scripts/test-syntax.ts"]
fn tracked_sources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files = Command::new("git")
        .current_dir(&root)
        .args(["ls-files", "-z", "--", "*.hml"])
        .output()
        .unwrap();
    assert!(
        files.status.success(),
        "git ls-files: {}",
        String::from_utf8_lossy(&files.stderr)
    );
    let inventory = std::str::from_utf8(&files.stdout).expect("tracked paths must be UTF-8");
    let mut parser = editor();
    let (mut checked, mut formatted, mut invalid, mut failed) = (0, 0, 0, 0);
    for name in inventory.split_terminator('\0') {
        checked += 1;
        let expected = INVALID
            .iter()
            .find(|(path, _)| *path == name)
            .map(|(_, msg)| *msg);
        let result = std::fs::read_to_string(root.join(name))
            .map_err(|e| format!("{name}: read input: {e}"))
            .and_then(|source| check(&mut parser, name, &source, expected));
        match result {
            Ok(()) if expected.is_some() => invalid += 1,
            Ok(()) => formatted += 1,
            Err(e) => {
                eprintln!("{e}");
                failed += 1;
            }
        }
    }
    println!(
        "tracked Hiko: checked={checked} formatted={formatted} expected-invalid={invalid} failed={failed}"
    );
    assert!(checked > 0, "git ls-files returned no tracked .hml files");
    assert_eq!(failed, 0);
    assert_eq!(invalid, INVALID.len(), "stale invalid fixture list");
    assert_eq!(checked, formatted + invalid);
}

#[test]
fn malformed_output_names_path_phase_and_location() {
    let error = parse(&mut editor(), "a b.hml", "formatted", "val x = )").unwrap_err();
    assert!(error.starts_with("a b.hml: formatted editor 1:"), "{error}");
}

#[test]
fn invalid_fixtures_require_the_expected_failure() {
    let mut editor = editor();
    let bad = "val x = 1 < 2 < 3";
    let diagnostic = common::normalized_ast(bad).unwrap_err();
    assert!(check(&mut editor, "bad.hml", bad, None).is_err());
    assert!(check(&mut editor, "bad.hml", bad, Some("wrong")).is_err());
    check(&mut editor, "bad.hml", bad, Some(&diagnostic)).unwrap();
    assert!(check(&mut editor, "bad.hml", "val x = 1", Some(&diagnostic)).is_err());
}
