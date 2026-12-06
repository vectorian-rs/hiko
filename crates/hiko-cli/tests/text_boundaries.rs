//! An environment value that is not valid UTF-8 fails the script instead of
//! reaching it as altered text, and the error does not echo the value.
#![cfg(all(unix, feature = "builtin-env"))]

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const VAR: &str = "HIKO_TEXT_BOUNDARY_TEST";

fn project() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hiko-text-boundaries-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("hiko.toml"),
        "[defaults]\npolicy = \"p\"\n[policies.p]\npath = \"p.toml\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("p.toml"),
        "[capabilities.env.get]\nenabled = true\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.hml"),
        format!("import __Builtin.Env\nval _ = BuiltinEnv.get \"{VAR}\"\n"),
    )
    .unwrap();
    dir
}

fn run(dir: &Path, value: Option<&[u8]>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hiko-cli"));
    command
        .current_dir(dir)
        .args(["run", "main.hml"])
        .env("NO_COLOR", "1")
        .env_remove(VAR);
    if let Some(value) = value {
        command.env(VAR, OsStr::from_bytes(value));
    }
    command.output().expect("hiko-cli should start")
}

#[test]
fn env_value_that_is_not_utf8_fails_without_echoing_it() {
    let dir = project();
    for value in [None, Some(&b"plain"[..])] {
        let output = run(&dir, value);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{value:?}: {stderr}");
    }
    let output = run(&dir, Some(b"secret\xff"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = fs::remove_dir_all(&dir);
    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr.contains(&format!("getenv: value of '{VAR}' is not valid Unicode")),
        "{stderr}"
    );
    assert!(!stderr.contains("secret"), "{stderr}");
}
