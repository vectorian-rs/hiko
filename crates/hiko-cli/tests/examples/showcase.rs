use super::{ExampleProject, example_project};
use std::{fs, process::Command};

const CORE: &str = "policies/core.policy.toml";

fn core_project(extra: &str) -> ExampleProject {
    let project = example_project(&[CORE, extra]);
    let path = project.0.join(CORE);
    let core = fs::read_to_string(&path).unwrap();
    fs::write(path, format!("{core}\n[limits]\nmax_work = 10_000_000\n")).unwrap();
    project
}

impl ExampleProject {
    fn expect(&self, command: &str, policy: &str, script: &str, stdout: &str, error: Option<&str>) {
        let output = Command::new(env!("CARGO_BIN_EXE_hiko-cli"))
            .current_dir(&self.0)
            .env("NO_COLOR", "1")
            .args([command, "--config", "hiko.toml", "--policy", policy, script])
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(if error.is_some() { 1 } else { 0 }),
            "{stderr}"
        );
        assert_eq!(output.stdout, stdout.as_bytes(), "{stderr}");
        if let Some(reason) = error {
            assert!(stderr.contains(reason), "{stderr}");
        }
    }
}

#[test]
fn showcase_readings_and_validation() {
    const SCRIPT: &str = "examples/showcase/readings.hml";
    let project = core_project(SCRIPT);
    project.expect(
        "run",
        "core",
        SCRIPT,
        "low -2, high 8\nno readings\nsoft 5, hard 5\nsoft is negative; hard is negative\n",
        None,
    );

    let source = fs::read_to_string(project.0.join(SCRIPT)).unwrap();
    fs::write(
        project.0.join("bad.hml"),
        source.replace("~2, 8", "~2, \"8\""),
    )
    .unwrap();
    project.expect(
        "check",
        "core",
        "bad.hml",
        "",
        Some("type mismatch: expected Int, found String"),
    );
}

#[test]
fn showcase_write_needs_authority() {
    let project = core_project("policies/should-fail-io.policy.toml");
    fs::write(
        project.0.join("write.hml"),
        "import Std.Filesystem\nval _ = Filesystem.write_text \"receipt\" \"ok\"\n",
    )
    .unwrap();
    let receipt = project.0.join("receipt");
    project.expect(
        "run",
        "core",
        "write.hml",
        "",
        Some("builtin 'write_file' was not registered by the active policy-filtered VM"),
    );
    assert!(!receipt.try_exists().unwrap());
    project.expect("run", "should-fail-io", "write.hml", "", None);
    assert_eq!(fs::read(receipt).unwrap(), b"ok");
}

#[test]
fn showcase_work_budget() {
    const SCRIPT: &str = "examples/limits/work_budget_demo.hml";
    let project = example_project(&[
        SCRIPT,
        "policies/work-demo-enough.policy.toml",
        "policies/work-demo-tight.policy.toml",
    ]);
    // The historical 16/15 pair both exhaust fuel. Change only private copies.
    for (name, budget) in [("work-demo-enough", 256), ("work-demo-tight", 128)] {
        let path = project.0.join(format!("policies/{name}.policy.toml"));
        let mut policy: toml::Table = fs::read_to_string(&path).unwrap().parse().unwrap();
        policy["limits"]["max_work"] = budget.into();
        fs::write(path, policy.to_string()).unwrap();
    }
    project.expect("run", "work-demo-enough", SCRIPT, "42\n", None);
    project.expect(
        "run",
        "work-demo-tight",
        SCRIPT,
        "",
        Some("fuel exhausted (execution limit reached)"),
    );
}

#[test]
fn showcase_println_charges_newline_before_output() {
    let project = example_project(&["policies/should-fail-io.policy.toml"]);
    for (text, stdout, error) in [
        ("abc", "abc\n", None),
        (
            "abcd",
            "",
            Some("stdout: io limit exceeded: 0 bytes used + 5 requested (max 4)"),
        ),
    ] {
        fs::write(
            project.0.join("print.hml"),
            format!("import Std.Stdio\nval _ = Stdio.println {text:?}\n"),
        )
        .unwrap();
        project.expect("run", "should-fail-io", "print.hml", stdout, error);
    }
}
