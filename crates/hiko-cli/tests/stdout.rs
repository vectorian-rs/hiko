#![cfg(all(
    unix,
    feature = "builtin-stdio",
    feature = "builtin-system",
    feature = "builtin-testing",
    feature = "cli-lock",
    feature = "loader-named-imports"
))]

mod common;

use std::{
    fs, io,
    process::{Command, Stdio},
};

#[test]
fn checked_stdout_reports_unwritable_descriptors() {
    let root = std::env::temp_dir().join(format!("hiko-stdout-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    common::write_project(
        &root,
        &["Stdio", "Option", "Result", "System"],
        r#"import Std.Stdio
import Std.Result
import Std.System
val _ = case Stdio.println "café" of
    Result.Ok _ => ()
  | Result.Err _ => System.exit 17
"#,
        "[capabilities.stdio.println]\nenabled = true\n[capabilities.system.exit]\nenabled = true\n",
    );
    let run = |stdout: Stdio| {
        Command::new(env!("CARGO_BIN_EXE_hiko-cli"))
            .current_dir(&root)
            .args(["run", "main.hml"])
            .stdout(stdout)
            .output()
            .unwrap()
    };
    let control = run(Stdio::piped());
    let path = root.join("sink");
    fs::write(&path, []).unwrap();
    let sink = fs::File::open(path).unwrap();
    let readonly = run(sink.try_clone().unwrap().into());
    let (reader, writer) = io::pipe().unwrap();
    drop(reader);
    let broken = run(writer.into());
    fs::remove_dir_all(root).unwrap();

    assert!(control.status.success(), "{control:?}");
    assert_eq!(control.stdout, "café\n".as_bytes());
    assert_eq!(broken.status.code(), Some(17), "{broken:?}");
    assert_eq!(sink.metadata().unwrap().len(), 0);
    // Unlike BrokenPipe, EBADF is terminal, not a recoverable Stdio.Io.
    assert_eq!(readonly.status.code(), Some(1), "{readonly:?}");
    assert!(String::from_utf8_lossy(&readonly.stderr).contains("stdout:"));
}
