#[path = "../../tests/common/mod.rs"]
mod common;
use common::{MANIFEST, Project};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
const HOST: &str = env!("CARGO_BIN_EXE_fixture-host");
const SIGNAL: &[(&str, &str)] = &[("Fixture.Signal", "fixture")];
const INVALID: &str = "import Fixture.Signal\nval _ = Signal.emit true";
const TWICE: &str = "import Fixture.Signal\nval _ = Signal.emit 42\nval _ = Signal.emit 42";

fn fixture(name: &str) -> Project {
    let p = Project::new(name);
    p.write("hiko.toml", MANIFEST);
    p.write("policy.toml", "[extensions.fixture]");
    p.write("main.hml", "import Fixture.Signal\nval _ = Signal.emit 42");
    p
}

fn rejected(cmd: &mut Command, cause: &str) {
    let out = cmd.env("FIXTURE_TRACE", "1").output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    assert!(
        error.contains(cause) && !error.contains("fixture:configure"),
        "{out:?}"
    );
}

fn check_limit(out: Output) {
    assert!(
        !out.status.success() && out.stdout == b"fixture:42\n",
        "{out:?}"
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("native call budget"));
}

fn success(out: Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn host_controls_the_entire_surface() {
    let p = fixture("direct");
    let enabled = ["modules", "--config", "hiko.toml"];
    p.inventory(&["modules"], "compiled", SIGNAL);
    p.inventory(&enabled, "enabled", SIGNAL);
    assert_eq!(p.invoke(&["check", "main.hml"], true), "OK\n");
    assert_eq!(p.invoke(&["run", "main.hml"], true), "fixture:42\n");
    for (mode, cause) in [
        ("invalid", "invalid"),
        ("mixed", "invalid host registration"),
        ("duplicate", "duplicate"),
        ("signature", "invalid type"),
        ("feature", "duplicate provider feature"),
    ] {
        for args in [
            &["modules"][..],
            &["build-vm", "policy.toml", "--out", "bad"],
            &[
                "build-vm",
                "policy.toml",
                "--script",
                "main.hml",
                "--out",
                "bad",
            ],
            &["check", "main.hml"],
            &["run", "main.hml"],
        ] {
            rejected(p.host().env("FIXTURE_REGISTRATION", mode).args(args), cause);
            assert!(!p.0.join("bad").exists());
        }
    }
    p.write("policy.toml", "");
    p.inventory(&enabled, "enabled", &[]);
    for command in ["check", "run"] {
        p.invoke(&[command, "main.hml"], false);
    }
}

#[test]
fn host_denies_before_any_callbacks_and_cannot_be_upgraded_by_policy() {
    let p = fixture("denied");
    let inventory = p
        .host()
        .env("FIXTURE_TRACE", "1")
        .args(["modules", "--config", "hiko.toml"])
        .output()
        .unwrap();
    assert!(inventory.stderr.is_empty(), "{inventory:?}");
    assert_eq!(success(inventory), "Fixture.Signal\tfixture\n");
    for command in ["check", "disasm", "run"] {
        let out = p
            .host()
            .env("FIXTURE_TRACE", "1")
            .args([command, "main.hml"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            stderr
                .lines()
                .filter(|line| *line == "fixture:configure")
                .count(),
            usize::from(command == "run"),
            "{stderr}"
        );
    }
    for registration in ["relative", "absolute"] {
        rejected(
            p.host().env("FIXTURE_REGISTRATION", registration).args([
                "build-vm",
                "policy.toml",
                "--out",
                "bad",
            ]),
            "--hiko-path",
        );
        assert!(!p.0.join("bad").exists());
    }
    for args in [
        &["check", "main.hml"][..],
        &["disasm", "main.hml"],
        &["run", "main.hml"],
        &["modules", "--config", "hiko.toml"],
        &["build-vm", "policy.toml", "--out", "bad"],
        &[
            "build-vm",
            "policy.toml",
            "--out",
            "bad",
            "--script",
            "main.hml",
        ],
    ] {
        rejected(
            p.host().env("FIXTURE_DENY", "1").args(args),
            if args[0] == "modules" {
                "unavailable extension or invalid extension table"
            } else {
                "trusted Rust host"
            },
        );
        assert!(!p.0.join("bad").exists());
    }
    p.write("main.hml", TWICE);
    check_limit(p.host().args(["run", "main.hml"]).output().unwrap());
    p.write("invalid.hml", INVALID);
    rejected(p.host().args(["run", "invalid.hml"]), "type mismatch");
    p.write("policy.toml", "[extensions.fixture]\nunknown = 1");
    for command in ["check", "disasm", "run"] {
        rejected(
            p.host().args([command, "main.hml"]),
            "extensions.fixture: expected empty table",
        );
    }
}

#[test]
fn strict_denial_precedes_provider_configuration() {
    let p = fixture("strict");
    fs::write(p.0.join("hiko.toml"), "[defaults]\npolicy='test'\nlib_cache='cache'\n[policies.test]\npath='policy.toml'\n[registries.local]\nurl='http://127.0.0.1:8000'\n[dependencies]\nStd={version='0.1.0', registry='local'}").unwrap();
    let mut lock: toml::Value = include_str!("../../../hiko.lock.toml").parse().unwrap();
    lock["packages"]
        .as_table_mut()
        .unwrap()
        .retain(|name, _| name == "Std");
    fs::write(p.0.join("hiko.lock.toml"), toml::to_string(&lock).unwrap()).unwrap();
    let std = &lock["packages"]["Std"];
    hiko_compile::compiler::store_cached_module(
        &p.0.join("cache"),
        &format!("{}/modules/System.hml", std["base_url"].as_str().unwrap()),
        std["modules"]["System"]
            .as_str()
            .unwrap()
            .strip_prefix("blake3:")
            .unwrap(),
        include_str!("../../../libraries/Std-v0.1.0/modules/System.hml"),
    )
    .unwrap();
    fs::write(p.0.join("main.hml"), "import Std.System\nval _ = ()").unwrap();
    p.invoke(&["run", "main.hml"], true);
    rejected(
        p.host().args(["run", "--strict", "main.hml"]),
        "not enabled by the active policy",
    );
}

fn build(dir: &Path) {
    success(
        Command::new(env!("CARGO"))
            .env_remove("CARGO_TARGET_DIR")
            .args(["build", "--offline", "--quiet"])
            .current_dir(dir)
            .output()
            .unwrap(),
    );
}

#[cfg(unix)]
#[test]
fn generation_refuses_a_different_source_with_the_same_package_and_export() {
    let p = fixture("substitution");
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixture");
    std::os::unix::fs::symlink(original.join("../../crates"), p.0.join("crates")).unwrap();
    let copy = p.0.join("extensions/fixture");
    fs::create_dir_all(copy.join("src")).unwrap();
    for file in ["Cargo.toml", "src/lib.rs"] {
        fs::copy(original.join(file), copy.join(file)).unwrap();
    }
    // The alternate checkout is accepted until only the implementation changes.
    p.invoke(
        &[
            "build-vm",
            "policy.toml",
            "--hiko-path",
            ".",
            "--out",
            "matching",
        ],
        true,
    );
    let lib = copy.join("src/lib.rs");
    let source = fs::read_to_string(&lib).unwrap();
    let changed = source.replace("fixture:42", "other:42");
    assert_ne!(source, changed);
    fs::write(lib, changed).unwrap();
    // Reject the provider before attempting to compile even an invalid sealed entry.
    fs::write(p.0.join("main.hml"), "val _ = Signal.emit true").unwrap();
    for sealed in [false, true] {
        let mut cmd = p.host();
        cmd.args([
            "build-vm",
            "policy.toml",
            "--hiko-path",
            ".",
            "--out",
            "bad",
        ]);
        if sealed {
            cmd.args(["--script", "main.hml"]);
        }
        rejected(&mut cmd, "provider source");
        assert!(!p.0.join("bad").exists());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn inventory_check_and_run_open_the_same_policy_in_a_non_utf8_directory() {
    use std::os::unix::ffi::OsStrExt;
    let p = fixture("policy-path");
    let dir = p.0.join(std::ffi::OsStr::from_bytes(b"non-utf8-\xff"));
    fs::create_dir(&dir).unwrap();
    for file in ["main.hml", "hiko.toml", "policy.toml"] {
        fs::rename(p.0.join(file), dir.join(file)).unwrap();
    }
    let invoke = |args: &[&str]| success(p.host().current_dir(&dir).args(args).output().unwrap());
    assert_eq!(
        invoke(&["modules", "--config", "hiko.toml"]),
        "Fixture.Signal\tfixture\n"
    );
    assert_eq!(invoke(&["check", "main.hml"]), "OK\n");
    assert_eq!(invoke(&["run", "main.hml"]), "fixture:42\n");
}

#[cfg(target_os = "linux")]
#[test]
fn generation_refuses_lossy_dependency_paths() {
    use std::os::unix::{ffi::OsStrExt, fs::symlink};
    let p = fixture("paths");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let invalid = p.0.join(std::ffi::OsStr::from_bytes(b"non-utf8-\xff"));
    fs::create_dir(&invalid).unwrap();
    fs::copy(
        repo.join("extensions/fixture/Cargo.toml"),
        invalid.join("Cargo.toml"),
    )
    .unwrap();
    fs::create_dir(p.0.join("extensions")).unwrap();
    symlink(&invalid, p.0.join("extensions/fixture")).unwrap();
    symlink(repo.join("crates"), p.0.join("crates")).unwrap();
    let reject = || {
        rejected(
            p.host().args([
                "build-vm",
                "policy.toml",
                "--hiko-path",
                ".",
                "--out",
                "bad",
            ]),
            "Cargo dependency path must be valid UTF-8",
        );
        assert!(!p.0.join("bad").exists());
    };
    reject();
    fs::remove_file(p.0.join("crates")).unwrap();
    fs::create_dir(p.0.join("crates")).unwrap();
    symlink(&invalid, p.0.join("crates/hiko-syntax")).unwrap();
    reject();
}

#[test]
#[ignore = "builds and executes two generated crates"]
fn script_argument_and_sealed_binaries_use_the_hosts_provider() {
    let p = fixture("generated");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let expected = p.invoke(&["run", "main.hml"], true);
    assert_eq!(expected, "fixture:42\n");
    for name in ["unsealed", "sealed"] {
        let mut args = vec![
            "build-vm",
            "policy.toml",
            "--out",
            name,
            "--hiko-path",
            repo.to_str().unwrap(),
        ];
        if name == "sealed" {
            args.extend(["--script", "main.hml"]);
        }
        let generated = p
            .host()
            .env(
                "FIXTURE_REGISTRATION",
                if name == "sealed" {
                    "absolute"
                } else {
                    "relative"
                },
            )
            .env("FIXTURE_TRACE", "1")
            .args(&args)
            .output()
            .unwrap();
        assert!(!String::from_utf8_lossy(&generated.stderr).contains("fixture:configure"));
        assert!(!success(generated).contains("Config:"));
        let dir = p.0.join(name);
        let manifest: toml::Table = fs::read_to_string(dir.join("Cargo.toml"))
            .unwrap()
            .parse()
            .unwrap();
        let dependency = &manifest["dependencies"]["fixture"];
        assert_eq!(
            dependency
                .get("default-features")
                .and_then(toml::Value::as_bool),
            Some(false)
        );
        let features = &dependency["features"];
        let enabled = fixture_signal::FIXTURE_EXPORT
            .features
            .iter()
            .filter_map(|(name, enabled)| enabled.then_some(*name))
            .collect::<Vec<_>>();
        assert!(enabled.contains(&"signal"));
        assert_eq!(features, &toml::Value::try_from(enabled).unwrap());
        assert!(
            fs::read_to_string(dir.join("src/main.rs"))
                .unwrap()
                .contains("&::fixture_signal::FIXTURE_EXPORT")
        );
        // Keep locked versions even if they are yanked from fresh resolution.
        fs::copy(repo.join("Cargo.lock"), dir.join("Cargo.lock")).unwrap();
        let manifest = dir.join("Cargo.toml");
        let assertions = cfg!(debug_assertions);
        let original = format!(
            "{}\n[profile.dev.package.fixture]\ndebug-assertions = {assertions}\n",
            fs::read_to_string(&manifest).unwrap()
        );
        fs::write(&manifest, &original).unwrap();
        build(&dir);
        let mut run = Command::new(dir.join("target/debug").join(name));
        run.current_dir(&p.0).env_clear();
        if name == "unsealed" {
            run.arg("main.hml");
        }
        run.env("FIXTURE_TRACE", "1");
        let out = run.output().unwrap();
        assert_eq!(out.stderr, b"fixture:configure\n");
        assert_eq!(success(out), expected);
        let path = dir.join("src/main.rs");
        let src = fs::read_to_string(&path).unwrap();
        let trusted = "hiko_vm::extension::NativeHost::Trusted { max_live_calls: 1, max_calls: 1 }";
        assert!(src.contains(trusted));
        if name == "sealed" {
            let mut extra = Command::new(run.get_program());
            assert!(!extra.arg("main.hml").output().unwrap().status.success());
        } else {
            p.write("invalid.hml", INVALID);
            rejected(
                Command::new(run.get_program())
                    .current_dir(&p.0)
                    .arg("invalid.hml"),
                "compile error",
            );
            p.write("twice.hml", TWICE);
            check_limit(
                Command::new(run.get_program())
                    .current_dir(&p.0)
                    .arg("twice.hml")
                    .output()
                    .unwrap(),
            );
        }
        for (limit, expected) in [
            ("max_live_calls", "native live call"),
            ("max_calls", "native call budget"),
        ] {
            let zero = trusted.replace(&format!("{limit}: 1"), &format!("{limit}: 0"));
            fs::write(&path, src.replace(trusted, &zero)).unwrap();
            build(&dir);
            let out = run.output().unwrap();
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
            assert!(
                err.contains(expected) && err.contains("fixture:configure"),
                "{err}"
            );
        }
        // Change just the compiled module (same pinned source and features),
        // then just Cargo's feature selection. Neither may reach configure.
        fs::write(&path, &src).unwrap();
        for changed in [
            original.replace(
                &format!("debug-assertions = {assertions}"),
                &format!("debug-assertions = {}", !assertions),
            ),
            original.replace(&features.to_string(), "[]"),
        ] {
            fs::write(&manifest, changed).unwrap();
            build(&dir);
            rejected(&mut run, "linked provider differs");
        }
        fs::write(manifest, original).unwrap();
        // Rebuild with the default Rust host. Neither the baked table nor the
        // script may reach configure, let alone the builtin.
        fs::write(path, src.replace(trusted, "Default::default()")).unwrap();
        build(&dir);
        rejected(&mut run, "trusted Rust host");
    }
}
