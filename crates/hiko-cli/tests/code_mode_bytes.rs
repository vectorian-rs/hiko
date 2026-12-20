//! Shell-free Code Mode baseline: binary reads under one root, no write or exec grant.
#![cfg(all(
    any(target_os = "macos", target_os = "linux"),
    feature = "cli-lock",
    feature = "builtin-filesystem",
    feature = "builtin-path",
    feature = "builtin-bytes",
    feature = "builtin-stdio"
))]

mod common;

use std::{fs, process::Command};

const SOURCE: &str = r#"import Std.Filesystem (read_bytes)
import Std.Bytes
import Std.Option (Some)
import Std.Result (Ok, Err)
import Std.Stdio (println)

fun inspect data =
  Bytes.length data = (6 : Natural) andalso
  (case (Bytes.get 0 data, Bytes.get 1 data, Bytes.get 4 data, Bytes.get 5 data) of
      (Some 0, Some 255, Some 13, Some 10) => true
    | _ => false) andalso
  (case Bytes.to_string data of
      Err (Bytes.InvalidUtf8 offset) => offset = (1 : Natural)
    | _ => false) andalso
  (case Result.bind Bytes.to_string (Bytes.slice 2 2 data) of
      Ok "é" => true
    | _ => false)

val _ = case read_bytes "-a $b;*.bin" of
    Ok data => println (if inspect data then "binary OK" else "unexpected bytes")
  | Err _ => println "read failed"
"#;

#[test]
fn inspect_binary_with_only_one_filesystem_grant() {
    let root = std::env::temp_dir().join(format!("hiko-code-mode-bytes-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir(root.join("input")).unwrap();
    let file = root.join("input/-a $b;*.bin");
    fs::write(&file, b"\x00\xff\xc3\xa9\r\n").unwrap();
    let policy = r#"
[capabilities]
bytes.length.enabled = true
bytes.get.enabled = true
bytes.slice.enabled = true
bytes.to_string.enabled = true
stdio.println.enabled = true
"#;
    common::write_project(
        &root,
        &["Filesystem", "Bytes", "Option", "Result", "Stdio"],
        SOURCE,
        policy,
    );
    let run = |args: &[&str], expected: Option<&str>| {
        let output = Command::new(env!("CARGO_BIN_EXE_hiko-cli"))
            .current_dir(&root)
            .env("NO_COLOR", "1")
            .args(args)
            .arg("main.hml")
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&output.stderr);
        if let Some(reason) = expected {
            assert_eq!(output.status.code(), Some(1), "{err}");
            assert!(err.contains(reason), "{err}");
            assert!(output.stdout.is_empty());
        } else {
            assert!(output.status.success(), "{err}");
            assert_eq!(output.stdout, b"binary OK\n");
        }
    };
    run(
        &["run"],
        Some("builtin 'read_file_bytes' was not registered"),
    );
    for limit in [5, 6, 7] {
        let granted = format!(
            r#"{policy}
[capabilities.filesystem.read_bytes]
enabled = true
folders = ["input"]
[limits]
max_file_read_bytes = {limit}
"#
        );
        fs::write(root.join("policy.toml"), granted).unwrap();
        let overflow = (limit < 6).then_some("read_file_bytes: result exceeds max_file_read_bytes");
        run(&["run"], overflow);
    }
    // Selecting a single name does not remove other imported bodies from strict checking.
    run(
        &["check", "--strict"],
        Some("builtin 'write_file' is not enabled"),
    );
    // A symlink cannot extend the read grant to a sibling of the input directory.
    fs::rename(&file, root.join("outside.bin")).unwrap();
    std::os::unix::fs::symlink("../outside.bin", &file).unwrap();
    run(&["run"], Some("read_file_bytes:"));
    fs::remove_dir_all(root).unwrap();
}
