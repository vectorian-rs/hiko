#![cfg(all(
    feature = "cli-lock",
    feature = "loader-named-imports",
    feature = "builtin-system",
    feature = "builtin-testing"
))]

mod common;

use std::{fs, process::Command};

#[test]
fn strict_reports_the_import_that_emitted_the_denied_builtin() {
    let root = std::env::temp_dir().join(format!("hiko-strict-source-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_hiko-cli"))
            .current_dir(&root)
            .env("NO_COLOR", "1")
            .args(args)
            .output()
            .unwrap()
    };
    for (prefix, line) in [("", 3), ("(* café *)\n", 4)] {
        // Std.System transitively imports __Builtin.SystemPanic. Its offsets
        // fit inside unrelated entry text, even when the prefix changes.
        let source = format!(
            "{prefix}(* {} *)\nimport Std.Option\nimport Std.System\nval _ = System.exit 37\n",
            "unrelated".repeat(16)
        );
        common::write_project(
            &root,
            &["Option", "System"],
            &source,
            "[capabilities.system.exit]\nenabled = true",
        );
        for command in ["check", "run"] {
            let output = run(&[command, "--strict", "main.hml"]);
            let err = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{err}");
            assert_eq!(err.matches("error:").count(), 1, "{err}");
            assert!(
                err.contains("builtin 'panic' is not enabled") && err.contains("policy 'test'"),
                "{err}"
            );
            assert!(
                err.contains(&format!("main.hml:{line}:1"))
                    && err.contains("import Std.System")
                    && err.contains("^^^^^^^^^^^^^^^^^"),
                "{err}"
            );
            assert!(
                !err.contains("unrelated") && !err.contains("__Builtin"),
                "{err}"
            );
        }
        // Without strict checking the granted exit runs.
        assert_eq!(run(&["run", "main.hml"]).status.code(), Some(37));
    }
    fs::remove_dir_all(root).unwrap();
}
