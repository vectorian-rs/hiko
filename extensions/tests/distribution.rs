use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command};

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

impl Project {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("hiko-dist-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("home")).unwrap();
        Self(root)
    }

    fn write(&self, name: &str, body: &str) {
        fs::write(self.0.join(name), body).unwrap();
    }

    fn invoke(&self, args: &[&str], success: bool) -> String {
        let binary = self.0.join("hiko");
        let out = Command::new(if binary.exists() {
            binary
        } else {
            env!("CARGO_BIN_EXE_hiko").into()
        })
        .current_dir(&self.0)
        .env_clear()
        .env("HOME", self.0.join("home"))
        .args(args)
        .output()
        .unwrap();
        assert_eq!(out.status.success(), success, "{args:?}: {out:?}");
        if success {
            String::from_utf8(out.stdout).unwrap()
        } else {
            assert!(out.stdout.is_empty(), "{out:?}");
            String::from_utf8(out.stderr).unwrap()
        }
    }

    fn inventory(&self, args: &[&str], scope: &str, expected: &[(&str, &str)]) {
        let plain = self.invoke(args, true);
        assert_eq!(
            plain,
            expected
                .iter()
                .map(|(name, provider)| format!("{name}\t{provider}\n"))
                .collect::<String>()
        );
        let mut args = args.to_vec();
        args.push("--json");
        let output: Value = serde_json::from_str(&self.invoke(&args, true)).unwrap();
        let modules: Vec<_> = expected
            .iter()
            .map(|(name, provider)| json!({"name":name,"provider":provider}))
            .collect();
        assert_eq!(output, json!({"scope":scope,"modules":modules}));
    }
}

const MANIFEST: &str = "[defaults]\npolicy='test'\n[policies.test]\npath='policy.toml'\n";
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
    p.write("hiko.toml", &format!("{MANIFEST}[registries.local]\nurl='http://127.0.0.1:8000'\n[dependencies]\nStd={{version='0.1.0', registry='local'}}"));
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
    p.write("hiko.lock.toml", "schema_version=1\n[packages]");
    assert!(p.invoke(&["check", "main.hml"], false).contains("missing"));
    assert_eq!(fs::read_dir(p.0.join("home")).unwrap().count(), 0);
}

#[cfg(feature = "ext-github")]
#[test]
#[ignore = "builds and executes a sealed GitHub host"]
fn sealed_github_host_runs_without_credentials() {
    let p = Project::new("github-sealed");
    p.write(
        "policy.toml",
        "[extensions.github]\nview=['vectorian-rs/hiko']",
    );
    p.write("main.hml", "import Github.Issue\nval _ = ()");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    p.invoke(
        &[
            "build-vm",
            "policy.toml",
            "--script",
            "main.hml",
            "--hiko-path",
            root.to_str().unwrap(),
            "--out",
            "github",
        ],
        true,
    );
    let dir = p.0.join("github");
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
#[test]
fn github_selection_is_shared_by_the_driver_and_generated_host() {
    let p = Project::new("github");
    p.write("hiko.toml", MANIFEST);
    p.write(
        "policy.toml",
        "[extensions.github]\nview=['vectorian-rs/hiko']",
    );
    p.write("main.hml", "import Github.Issue\nval _ = ()");
    for command in ["check", "run"] {
        p.invoke(&[command, "main.hml"], true);
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    p.invoke(
        &[
            "build-vm",
            "policy.toml",
            "--hiko-path",
            root.to_str().unwrap(),
            "--out",
            "github",
        ],
        true,
    );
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
