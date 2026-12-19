mod common;
use common::{MANIFEST, Project};
#[cfg(any(feature = "ext-aws", feature = "ext-github"))]
use std::{fs, process::Command};
const HOST: &str = env!("CARGO_BIN_EXE_hiko");
const AWS: &[(&str, &str)] = &[
    ("Aws.CloudWatch", "aws"),
    ("Aws.Config", "aws"),
    ("Aws.S3", "aws"),
    ("Aws.SQS", "aws"),
];

#[test]
fn inventory_matches_the_linked_and_enabled_modules() {
    let p = Project::new("inventory");
    let mut expected = Vec::new();
    if cfg!(feature = "ext-aws") {
        expected.extend_from_slice(AWS);
    }
    if cfg!(feature = "ext-github") {
        expected.push(("Github.Issue", "github"));
    }
    p.inventory(&["modules"], "compiled", &expected);
    p.write("hiko.toml", MANIFEST);
    p.write("policy.toml", "");
    let default = ["modules", "--config", "hiko.toml"];
    p.inventory(&default, "enabled", &[]);
    p.invoke(
        &[
            "modules",
            "--config",
            "hiko.toml",
            "--policy",
            "missing",
            "--json",
        ],
        false,
    );
    for policy in [
        "[extensions.unknown]",
        "[extensions.github]\nbogus=true",
        "[extensions]\ngithub = [[], [], [], []]",
        "[extensions.aws]\ns3='private-value'",
    ] {
        p.write("policy.toml", policy);
        assert!(!p.invoke(&default, false).contains("private-value"));
        assert!(
            !p.invoke(&["modules", "--config", "hiko.toml", "--json"], false)
                .contains("private-value")
        );
        for sealed in [false, true] {
            let mut args = vec!["build-vm", "policy.toml", "--out", "out"];
            if sealed {
                args.extend(["--script", "missing.hml"]);
            }
            let err = p.invoke(&args, false);
            assert!(err.contains("extension"), "{err}");
            assert!(!p.0.join("out").exists());
        }
    }
    p.write(
        "policy.toml",
        "[extensions.aws]\nsso_profiles=['not-for-display']",
    );
    if cfg!(feature = "ext-aws") {
        p.inventory(&default, "enabled", AWS);
        p.inventory(
            &["modules", "--config", "hiko.toml", "--policy", "test"],
            "enabled",
            AWS,
        );
    } else {
        p.invoke(&default, false);
    }
}

#[cfg(feature = "ext-aws")]
#[test]
fn copied_executable_needs_only_a_matching_project_and_never_repairs_pins() {
    let p = Project::new("offline");
    fs::copy(env!("CARGO_BIN_EXE_hiko"), p.0.join("hiko")).unwrap();
    let mut lock: toml::Value = include_str!("../../hiko.lock.toml").parse().unwrap();
    lock["packages"]
        .as_table_mut()
        .unwrap()
        .retain(|name, _| name == "Std");
    let pins = toml::to_string(&lock).unwrap();
    let manifest = format!(
        "{MANIFEST}[registries.local]\nurl='http://127.0.0.1:8000'\n[dependencies]\nStd={{version='0.1.0', registry='local'}}"
    );
    p.write("hiko.toml", &manifest);
    p.write("hiko.lock.toml", &pins);
    p.write("policy.toml", "[extensions.aws]");
    p.write("std.hml", "import Std.Result\nval _ = ()");
    p.invoke(&["inspect-work", "std.hml"], true);
    p.write("main.hml", "import Aws.S3\nval _ = ()");
    for command in ["check", "run"] {
        p.invoke(&[command, "main.hml"], true);
        let out = Command::new(p.0.join("hiko"))
            .current_dir(&p.0)
            .env_clear()
            .args([command, "main.hml"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    let mut seal = vec![
        "build-vm",
        "policy.toml",
        "--script",
        "main.hml",
        "--hiko-path",
        concat!(env!("CARGO_MANIFEST_DIR"), "/.."),
        "--out",
        "sealed",
    ];
    let err = p.invoke(&seal, false);
    assert!(
        err.contains("needs Std.Result, which this artifact does not embed"),
        "{err}"
    );
    seal.extend(["--lock", "hiko.lock.toml"]);
    p.invoke(&seal, true);
    p.write("policy.toml", "");
    for command in ["check", "run"] {
        p.invoke(&[command, "main.hml"], false);
    }
    p.write("policy.toml", "[extensions.aws]");
    // Even an unrelated pin is part of the complete matching identity.
    lock["packages"]["Std"]["modules"]["System"] = format!("blake3:{}", "0".repeat(64)).into();
    p.write("hiko.lock.toml", &toml::to_string(&lock).unwrap());
    for command in ["check", "run"] {
        let message = p.invoke(&[command, "main.hml"], false);
        assert!(
            message.contains("differ from bundled package Std")
                && !message.contains("source differs from the lockfile"),
            "{message}"
        );
    }
    // A different registry needs the external cache, even with identical pins.
    p.write("hiko.lock.toml", &pins.replace(":8000", ":8001"));
    p.write("hiko.toml", &manifest.replace(":8000", ":8001"));
    let out = p
        .host()
        .env_remove("HOME")
        .args(["check", "main.hml"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(
        error.contains(
            "module Aws.S3 of extension 'aws' needs Std.Result: \
                        cannot determine module cache directory; HOME is not set"
        ),
        "{error}"
    );
    p.write("hiko.lock.toml", "schema_version=1\n[packages]");
    assert!(p.invoke(&["check", "main.hml"], false).contains("missing"));
    assert_eq!(fs::read_dir(p.0.join("home")).unwrap().count(), 0);
}

#[cfg(feature = "ext-github")]
#[test]
#[ignore = "builds and executes a sealed GitHub host"]
fn sealed_github_host_runs_without_credentials() {
    let p = github_project("github-sealed", true);
    let dir = p.0.join("github");
    // Seed offline resolution with the builtin-all workspace's locked versions.
    fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../Cargo.lock"),
        dir.join("Cargo.lock"),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .env_remove("CARGO_TARGET_DIR")
            .args(["build", "--offline", "--quiet"])
            .current_dir(&dir)
            .status()
            .unwrap()
            .success()
    );
    let run = Command::new(dir.join("target/debug/github"))
        .env_clear()
        .current_dir(&p.0)
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
}

#[cfg(feature = "ext-github")]
fn github_project(name: &str, sealed: bool) -> Project {
    let p = Project::new(name);
    p.write(
        "policy.toml",
        "[extensions.github]\nview=['vectorian-rs/hiko']",
    );
    p.write("hiko.toml",&format!("{MANIFEST}[registries.local]\nurl='http://127.0.0.1:8000'\n[dependencies]\nStd={{version='0.1.0', registry='local'}}"));
    let mut lock: toml::Value = include_str!("../../hiko.lock.toml").parse().unwrap();
    lock["packages"]
        .as_table_mut()
        .unwrap()
        .retain(|name, _| name == "Std");
    p.write("hiko.lock.toml", &toml::to_string(&lock).unwrap());
    p.write("main.hml", "import Github.Issue\nval _ = ()");
    let mut args = vec![
        "build-vm",
        "policy.toml",
        "--hiko-path",
        concat!(env!("CARGO_MANIFEST_DIR"), "/.."),
        "--out",
        "github",
    ];
    if sealed {
        args.extend(["--script", "main.hml", "--lock", "hiko.lock.toml"]);
    } else {
        for command in ["check", "run"] {
            p.invoke(&[command, "main.hml"], true);
        }
    }
    p.invoke(&args, true);
    p
}

#[cfg(all(unix, feature = "ext-github"))]
#[test]
fn fake_gh_orders_actions_and_stops_at_first_failure() {
    use std::os::unix::fs::PermissionsExt;
    let p = github_project("fake-gh", false);
    p.write("policy.toml", "[extensions.github]\nupdate=['a/b']");
    let script = r#"#!/bin/sh
printf '%s\n' "$2" >> calls
case "$2" in
 close) exit 0;;
 reopen) printf 'secret' >&2; exit 17;;
 *) exit 99;;
esac
"#;
    p.write("gh", script);
    fs::set_permissions(p.0.join("gh"), fs::Permissions::from_mode(0o700)).unwrap();
    p.write(
        "main.hml",
        r#"import Github.Issue
import Std.Result
import Std.System
val _ = case Issue.update "a/b" 1 [Issue.close,Issue.reopen,Issue.close] of
    Result.Err (Issue.Update {completed=n,cause=Issue.Exited code}) =>
      if n = 1 andalso code = 17 then () else System.panic "wrong count or status"
  | _ => System.panic "expected failure""#,
    );
    let run = || {
        p.host()
            .env("PATH", &p.0)
            .args(["run", "main.hml"])
            .output()
            .unwrap()
    };
    let out = run();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!String::from_utf8_lossy(&out.stderr).contains("secret"));
    let calls = p.0.join("calls");
    assert_eq!(fs::read_to_string(&calls).unwrap(), "close\nreopen\n");
    // Discarded diagnostics must not mask a failed action or invalidate
    // the preceding acknowledgement, even when they aren't UTF-8.
    fs::remove_file(&calls).unwrap();
    p.write(
        "gh",
        r#"#!/bin/sh
echo "$2" >> calls
printf '\377' >&2
case "$2" in
 close) exit 0;;
 reopen) printf 'secret' >&2; exit 17;;
 *) exit 99;;
esac
"#,
    );
    let out = run();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(fs::read_to_string(&calls).unwrap(), "close\nreopen\n");
    // Both streams are counted even when neither is returned to Hiko.
    p.write(
        "gh",
        r#"#!/bin/sh
echo "$2" >> calls
printf '1234'
printf 'abcd' >&2
case "$2" in close) exit 0;; reopen) exit 17;; *) exit 99;; esac
"#,
    );
    for (limit, success) in [
        ("max_exec_output_bytes=4", true),
        ("max_exec_output_bytes=3", false),
        ("max_io_bytes=16", true),
        ("max_io_bytes=15", false),
    ] {
        fs::remove_file(&calls).unwrap();
        p.write(
            "policy.toml",
            &format!("[limits]\n{limit}\n[extensions.github]\nupdate=['a/b']"),
        );
        let out = run();
        assert_eq!(out.status.success(), success, "{limit}: {out:?}");
        let expected = if limit == "max_exec_output_bytes=3" {
            "close\n"
        } else {
            "close\nreopen\n"
        };
        assert_eq!(fs::read_to_string(&calls).unwrap(), expected);
    }
    p.write("gh", script);
    for limit in [
        "max_host_work=0",
        "max_exec_output_bytes=4",
        "max_io_bytes=4",
    ] {
        if calls.exists() {
            fs::remove_file(&calls).unwrap();
        }
        p.write(
            "policy.toml",
            &format!("[limits]\n{limit}\n[extensions.github]\nupdate=['a/b']"),
        );
        let out = run();
        assert!(!out.status.success(), "{limit}");
        if limit.starts_with("max_host_work") {
            assert!(!calls.exists());
        } else {
            assert_eq!(fs::read_to_string(&calls).unwrap(), "close\nreopen\n");
        }
    }
    // A child can close both pipes before exiting. The wait loop must still
    // enforce the same operation deadline, without starting the next edit.
    fs::remove_file(&calls).unwrap();
    p.write(
        "policy.toml",
        "[limits]\nexec_timeout_ms=300\n[extensions.github]\nupdate=['a/b']",
    );
    p.write(
        "gh",
        "#!/bin/sh\necho \"$2\" >> calls\nexec 1>&- 2>&-\nexec /bin/sleep 2\n",
    );
    let out = run();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("provider deadline exceeded"), "{err}");
    assert_eq!(fs::read_to_string(&calls).unwrap(), "close\n");
}

#[cfg(feature = "ext-github")]
#[test]
fn github_selection_is_shared_by_the_driver_and_generated_host() {
    let p = github_project("github", false);
    let main = fs::read_to_string(p.0.join("github/src/main.rs")).unwrap();
    for text in [
        "vectorian-rs/hiko",
        "hiko_ext_github::GITHUB",
        "registry.select(&config)",
        "selection.prepare()",
        "NativeHost::Trusted { max_live_calls: 32, max_calls: 100000 }",
        "prepared.into_builder_for_generated",
    ] {
        assert!(main.contains(text), "missing {text}");
    }
    let manifest = fs::read_to_string(p.0.join("github/Cargo.toml")).unwrap();
    assert!(manifest.contains("hiko-ext-github = { path = "));
    assert!(!manifest.contains("hiko-ext-aws"));
}
