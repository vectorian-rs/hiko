//! #280 A1, section 1: the changed `Std.Filesystem` exports resolve to their
//! canonical types against the pinned Std, and only the owning module gives
//! them their native identity.
#![cfg(feature = "loader-integrity-blake3")]

use hiko_compile::compiler::{Compiler, ModuleLoaderOptions};
use hiko_syntax::{lexer::Lexer, parser::Parser};
use std::path::Path;

fn check(source: &str) -> Result<(), String> {
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let program = Parser::new(Lexer::new(source, 0).tokenize().unwrap())
        .parse_program()
        .unwrap();
    Compiler::compile_file_with_options(
        program,
        &crate_root.join("std_outcome_interfaces.hml"),
        ModuleLoaderOptions {
            local_package_root: Some(crate_root.join("../../libraries")),
            cache_dir: Some(
                std::env::temp_dir().join(format!("hiko-std-outcomes-{}", std::process::id())),
            ),
            ..Default::default()
        },
    )
    .map(|_| ())
    .map_err(|error| format!("{error:?}"))
}

/// The type the compiler infers for `expr`, read from its mismatch with `Unit`.
#[cfg(feature = "builtin-filesystem")]
fn type_of(imports: &str, expr: &str) -> String {
    let error = check(&format!("{imports}\nval _ : Unit = {expr}")).unwrap_err();
    error
        .split_once("expected ")
        .and_then(|(_, rest)| rest.split_once(", found Unit"))
        .map_or(error.clone(), |(ty, _)| ty.to_string())
}

#[cfg(feature = "builtin-filesystem")]
#[test]
fn changed_filesystem_exports_have_canonical_types() {
    for (expr, ty) in [
        (
            "Filesystem.read_text",
            "String -> Result.Result(String, Filesystem.Error)",
        ),
        (
            "Filesystem.read_bytes",
            "String -> Result.Result(Bytes, Filesystem.Error)",
        ),
        (
            "Filesystem.write_text",
            "String -> String -> Result.Result(Unit, Filesystem.Error)",
        ),
        (
            "Filesystem.exists",
            "String -> Result.Result(Bool, Filesystem.Error)",
        ),
        (
            "Filesystem.is_directory",
            "String -> Result.Result(Bool, Filesystem.Error)",
        ),
        (
            "Filesystem.is_regular_file",
            "String -> Result.Result(Bool, Filesystem.Error)",
        ),
        (
            "Filesystem.remove",
            "String -> Result.Result(Unit, Filesystem.Error)",
        ),
        (
            "Filesystem.create_directory",
            "String -> Result.Result(Unit, Filesystem.Error)",
        ),
        (
            "Filesystem.list_entries",
            "String -> Result.Result(List(String), Filesystem.Error)",
        ),
        (
            "Filesystem.glob_matches",
            "String -> Result.Result(List(String), Filesystem.Error)",
        ),
        (
            "Filesystem.walk",
            "String -> Result.Result(List(String), Filesystem.Error)",
        ),
        ("Filesystem.InvalidPattern", "Filesystem.Error"),
        ("Filesystem.InvalidPathEncoding", "Filesystem.Error"),
        ("Filesystem.NotFound", "Filesystem.IoKind"),
        ("Filesystem.Io", "Filesystem.IoKind -> Filesystem.Error"),
        ("Filesystem.PermissionDenied", "Filesystem.IoKind"),
        ("Filesystem.InvalidUtf8", "Int -> Filesystem.Error"),
    ] {
        assert_eq!(type_of("import Std.Filesystem", expr), ty, "{expr}");
    }
    // The canonical annotations compile, with qualified and selective imports.
    check(
        "import Std.Filesystem\nimport Std.Result (type Result)\n\
         val read : String -> Result(String, Filesystem.Error) = Filesystem.read_text",
    )
    .unwrap();
    check("import Std.Filesystem (type Error, Io, NotFound)\nval e : Error = Io NotFound").unwrap();
    // The old type no longer fits.
    let error = check("import Std.Filesystem\nval read : String -> String = Filesystem.read_text")
        .unwrap_err();
    assert!(error.contains("type mismatch"), "{error}");
}

#[cfg(feature = "builtin-filesystem")]
#[test]
fn lookalikes_and_raw_calls_get_no_native_identity() {
    for source in [
        // An importer's own Error is a different type.
        "import Std.Filesystem\n\
         datatype Error = NotFound | PermissionDenied | InvalidUtf8 of Int\n\
         val e : Error = Filesystem.Io Filesystem.NotFound",
        // So is an importer's own Result.
        "import Std.Filesystem\n\
         datatype R(a, e) = Ok of a | Err of e\n\
         val r : R(String, Filesystem.Error) = Filesystem.run (fn () => Filesystem.read_text \"x\")",
    ] {
        let error = check(source).unwrap_err();
        assert!(error.contains("type mismatch"), "{source}: {error}");
    }
    // The raw builtin is internal to its owner.
    let error = check("val r = read_file \"x\"").unwrap_err();
    assert!(error.contains("internal"), "{error}");
}

#[cfg(not(feature = "builtin-filesystem"))]
#[test]
fn filesystem_needs_its_feature() {
    let error = check("import Std.Filesystem").unwrap_err();
    assert!(
        error.contains("enable cargo feature 'builtin-filesystem'"),
        "{error}"
    );
}
