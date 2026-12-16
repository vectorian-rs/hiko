#![cfg(feature = "host")]
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
impl Project {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("hiko-fixture-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::write(
            root.join("hiko.toml"),
            "[defaults]\npolicy='test'\n[policies.test]\npath='policy.toml'",
        )
        .unwrap();
        fs::write(root.join("policy.toml"), "[extensions.fixture]").unwrap();
        fs::write(
            root.join("main.hml"),
            "import Fixture.Signal\nval _ = Signal.emit 42",
        )
        .unwrap();
        Self(root)
    }
    fn host(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_fixture-host"));
        cmd.env_clear().current_dir(&self.0);
        cmd
    }
    fn invoke(&self, args: &[&str]) -> String {
        success(self.host().args(args).output().unwrap())
    }
}
fn success(out: Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn host_controls_the_entire_surface() {
    let p = Project::new("direct");
    assert_eq!(p.invoke(&["modules"]), "Fixture.Signal\tfixture\n");
    assert_eq!(
        p.invoke(&["modules", "--config", "hiko.toml"]),
        "Fixture.Signal\tfixture\n"
    );
    assert_eq!(p.invoke(&["check", "main.hml"]), "OK\n");
    assert_eq!(p.invoke(&["run", "main.hml"]), "fixture:42\n");
    for (mode, cause) in [
        ("invalid", "invalid"),
        ("duplicate", "duplicate"),
        ("signature", "invalid type"),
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
            let out = p
                .host()
                .env("FIXTURE_REGISTRATION", mode)
                .args(args)
                .output()
                .unwrap();
            assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
            assert!(
                String::from_utf8_lossy(&out.stderr).contains(cause),
                "{out:?}"
            );
            assert!(!p.0.join("bad").exists());
        }
    }
    fs::write(p.0.join("policy.toml"), "").unwrap();
    assert_eq!(p.invoke(&["modules", "--config", "hiko.toml"]), "");
    for command in ["check", "run"] {
        let out = p.host().args([command, "main.hml"]).output().unwrap();
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
}

#[test]
#[ignore = "builds and executes two generated crates"]
fn script_argument_and_sealed_binaries_use_the_hosts_provider() {
    let p = Project::new("generated");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let expected = p.invoke(&["run", "main.hml"]);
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
        p.invoke(&args);
        let dir = p.0.join(name);
        success(
            Command::new(env!("CARGO"))
                .env_remove("CARGO_TARGET_DIR")
                .args(["build", "--quiet"])
                .current_dir(&dir)
                .output()
                .unwrap(),
        );
        let mut run = Command::new(dir.join("target/debug").join(name));
        run.current_dir(&p.0).env_clear();
        if name == "unsealed" {
            run.arg("main.hml");
        }
        assert_eq!(success(run.output().unwrap()), expected);
        if name == "sealed" {
            assert!(!run.arg("main.hml").output().unwrap().status.success());
        }
    }
}
