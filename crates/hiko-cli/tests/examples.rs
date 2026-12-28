//! The examples that must fail: the `should_fail_io_*` scripts under the
//! `should-fail-io` policy, and the import cycle in `cycle_a.hml`.
//! `tools/run_all.hml` skips them, so this is what checks them.

use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Seed the project's private module cache from local packages without network access.
#[cfg(all(feature = "cli-lock", feature = "loader-named-imports"))]
fn populate_module_cache(project: &Path) {
    let cache = project.join(".hiko-cache");
    for package in fs::read_dir(repo_root().join("libraries")).unwrap() {
        let package = package.unwrap();
        let name = package.file_name().to_string_lossy().into_owned();
        let Some((_, _version)) = name.split_once("-v") else {
            continue; // _assets and loose files are not packages
        };
        let modules = package.path().join("modules");
        if !modules.is_dir() {
            continue;
        }
        let base = format!("http://127.0.0.1:8000/{name}/modules");
        let mut pending = vec![modules.clone()];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "hml") {
                    continue;
                }
                let source = std::fs::read_to_string(&path).unwrap();
                let hash = hiko_common::blake3_hex(source.as_bytes());
                let relative = path
                    .strip_prefix(&modules)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let url = format!("{base}/{relative}");
                hiko_compile::compiler::store_cached_module(&cache, &url, &hash, &source).unwrap();
            }
        }
    }
}

/// Without the loader features the cache cannot be read either; the example
/// runs that need it are feature-gated with the binary surface they test.
#[cfg(not(all(feature = "cli-lock", feature = "loader-named-imports")))]
fn populate_module_cache(_project: &Path) {}

/// Runs `script` under `policy` with `stdin` and returns (success, stderr).
fn run(script: &str, policy: &str, stdin: &[u8]) -> (bool, String) {
    run_with(&["run"], script, policy, stdin)
}

/// `run` with another subcommand, such as `check --strict`.
fn run_with(command: &[&str], script: &str, policy: &str, stdin: &[u8]) -> (bool, String) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let root = repo_root();
    ONCE.call_once(|| populate_module_cache(&root));
    let (status, stderr) = run_in(&root, command, script, policy, stdin);
    (status.success(), stderr)
}

fn run_in(
    root: &Path,
    command: &[&str],
    script: &str,
    policy: &str,
    stdin: &[u8],
) -> (ExitStatus, String) {
    let child = Command::new(env!("CARGO_BIN_EXE_hiko-cli"))
        .current_dir(root)
        .env("NO_COLOR", "1")
        .args(command)
        .args(["--config", "hiko.toml", "--policy", policy, script])
        .stdin(if stdin.is_empty() {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("hiko-cli should start");
    finish(child, script, stdin).unwrap_or_else(|message| panic!("{message}"))
}

fn finish(mut child: Child, script: &str, stdin: &[u8]) -> Result<(ExitStatus, String), String> {
    let delivery = child
        .stdin
        .take()
        .map_or(Ok(()), |mut pipe| pipe.write_all(stdin));
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    delivery.map_err(|error| {
        format!(
            "{script}: stdin write failed: {error}; {}: {stderr}",
            out.status
        )
    })?;
    Ok((out.status, stderr))
}

#[test]
fn failed_stdin_delivery_reports_child_failure() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hiko-cli"))
        .arg("invalid-command")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Keep the writer but wait for the reader to exit before writing.
    let pipe = child.stdin.take();
    let status = child.wait().unwrap();
    child.stdin = pipe;
    let message = finish(child, "early.hml", b"input").unwrap_err();
    assert!(
        message.contains("early.hml: stdin write failed"),
        "{message}"
    );
    assert!(message.contains(&status.to_string()), "{message}");
    assert!(
        message.contains("Unknown command: invalid-command"),
        "{message}"
    );
}

/// Check inferred collection domains through injected functions and Pid payloads without
/// timing a benchmark, starting a server, or issuing a network request.
#[cfg(all(
    feature = "builtin-all",
    feature = "cli-lock",
    feature = "loader-named-imports"
))]
#[test]
fn constrained_length_callers_typecheck() {
    for path in [
        "benchmarks/string_args.hml",
        "benchmarks/read_sequential.hml",
        "benchmarks/fanout_read.hml",
        "benchmarks/fanout_read_sequential.hml",
        "examples/http/http_client_test.hml",
        "examples/filesystem/pipeline.hml",
    ] {
        let policy = if path.starts_with("benchmarks/") {
            "benchmark"
        } else {
            "test-runner"
        };
        let (ok, stderr) = run_with(&["check"], path, policy, b"");
        assert!(ok, "{path}: {stderr}");
    }
}

#[test]
fn should_fail_io_examples_fail_on_the_io_limit() {
    check_glob_io_limit();
    let cases = [
        ("list_dir", "list_dir: io limit exceeded"),
        ("read_file", "read_file: result exceeds max_io_bytes"),
        (
            "read_file_bytes",
            "read_file_bytes: result exceeds max_io_bytes",
        ),
        ("stdin", "read_stdin: io limit exceeded"),
        ("stdout", "stdout: io limit exceeded"),
        ("walk_dir", "walk_dir: io limit exceeded"),
        ("write_file", "write_file: io limit exceeded"),
    ];
    let output = repo_root().join("target/should_fail_io_output.txt");
    let _ = std::fs::remove_file(&output);

    for (name, expected) in cases {
        let script = format!("examples/limits/should_fail_io_{name}.hml");
        let stdin: &[u8] = if name == "stdin" { b"abcdef" } else { b"" };
        let (ok, stderr) = run(&script, "should-fail-io", stdin);
        assert!(!ok, "{script} should fail");
        assert!(stderr.contains(expected), "{script}: {stderr}");
    }
    assert!(!output.exists(), "write_file must fail before writing");
}

#[derive(Debug)]
struct ExampleProject(PathBuf);

impl ExampleProject {
    fn create(dir: &Path) -> io::Result<Self> {
        let builder = &mut fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(builder, 0o700);
        builder.create(dir)?;
        Ok(Self(dir.to_owned()))
    }

    fn allocate(parent: &Path, nonce: u128) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};

        // Concurrent callers can sample the same time. Only mkdir grants ownership.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = parent.join(format!("hiko-example-{}-{nonce}-{id}", std::process::id()));
        Self::create(&dir).unwrap_or_else(|err| panic!("create {}: {err:?}", dir.display()))
    }

    fn temporary() -> Self {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        Self::allocate(&std::env::temp_dir(), nonce)
    }
}

impl Drop for ExampleProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn example_project(files: &[&str]) -> ExampleProject {
    let project = ExampleProject::temporary();
    let root = &project.0;
    let repo = repo_root();
    for path in ["hiko.toml", "hiko.lock.toml"]
        .into_iter()
        .chain(files.iter().copied())
    {
        let dest = root.join(path);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(dest, fs::read(repo.join(path)).unwrap()).unwrap();
    }
    populate_module_cache(root);
    project
}

fn assert_absent(path: &Path) {
    assert_eq!(
        fs::symlink_metadata(path).unwrap_err().kind(),
        ErrorKind::NotFound,
        "{}",
        path.display()
    );
}

#[test]
fn example_project_parallel_isolation() {
    let outer = ExampleProject::temporary();
    let parent = &outer.0;
    let start = &std::sync::Barrier::new(4);
    let projects = std::thread::scope(|scope| {
        let workers = [0u8, 1, 2, 3].map(|marker| {
            scope.spawn(move || {
                start.wait();
                let project = ExampleProject::allocate(parent, 42);
                fs::write(project.0.join("marker"), [marker]).unwrap();
                project
            })
        });
        workers.map(|worker| worker.join().unwrap())
    });

    let paths = projects.each_ref().map(|project| project.0.clone());
    for (i, path) in paths.iter().enumerate() {
        assert_eq!(path.parent(), Some(parent.as_path()));
        assert!(!paths[..i].contains(path));
        let metadata = fs::symlink_metadata(path).unwrap();
        assert!(metadata.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(metadata.permissions().mode() & 0o777, 0o700);
        }
        assert_eq!(fs::read(path.join("marker")).unwrap(), [i as u8]);
    }

    let [peers @ .., last] = projects;
    drop(last);
    assert_absent(&paths[3]);
    for (i, peer) in peers.iter().enumerate() {
        assert_eq!(fs::read(peer.0.join("marker")).unwrap(), [i as u8]);
    }
    drop(peers);
    for path in &paths {
        assert_absent(path);
    }
}

#[test]
fn example_project_exclusive_ownership() {
    let outer = ExampleProject::temporary();
    let sibling = ExampleProject::create(&outer.0.join("occupied")).unwrap();
    let marker = sibling.0.join("marker");
    fs::write(&marker, b"owned").unwrap();
    assert_eq!(
        ExampleProject::create(&sibling.0).unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&marker).unwrap(), b"owned");

    let missing = outer.0.join("missing");
    assert_eq!(
        ExampleProject::create(&missing.join("child"))
            .unwrap_err()
            .kind(),
        ErrorKind::NotFound
    );
    assert_absent(&missing);

    let path = outer.0.join("unwind");
    let child = ExampleProject::create(&path).unwrap();
    let panic = std::panic::catch_unwind(move || {
        fs::write(child.0.join("marker"), b"seeded").unwrap();
        panic!("after seeding");
    })
    .unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"after seeding"));
    assert_absent(&path);
    assert_eq!(fs::read(marker).unwrap(), b"owned");
}

#[cfg(all(feature = "cli-lock", feature = "builtin-default"))]
#[path = "examples/showcase.rs"]
mod showcase;

// Rooted glob collects the whole allowed folder before charging any matches.
// A transient checkout entry can therefore turn this into an ordinary Err.
fn check_glob_io_limit() {
    const SCRIPT: &str = "examples/limits/should_fail_io_glob.hml";
    const POLICY: &str = "policies/should-fail-io.policy.toml";
    let project = example_project(&[POLICY, SCRIPT]);
    let root = &project.0;
    let run = |script| run_in(root, &["run"], script, "should-fail-io", b"");
    let (status, stderr) = run(SCRIPT);
    assert_eq!(status.code(), Some(1), "{SCRIPT}: {stderr}");
    assert!(
        stderr
            .lines()
            .any(|line| line.starts_with("error: glob: io limit exceeded:")
                && line.ends_with("(max 4)")),
        "{SCRIPT}: {stderr}"
    );

    // Success alone would also accept the example discarding Err or Ok [].
    let mut policy: toml::Table = fs::read_to_string(root.join(POLICY))
        .unwrap()
        .parse()
        .unwrap();
    policy["limits"]["max_io_bytes"] = 1_000_000.into();
    fs::write(root.join(POLICY), policy.to_string()).unwrap();
    fs::write(
        root.join("observe.hml"),
        r#"import Std.Filesystem
import Std.Result
val _ = case Filesystem.glob_matches "examples/**/*.hml" of
    Result.Ok (_ :: []) => ()
  | _ => let val bad = 1 / 0 in () end
"#,
    )
    .unwrap();
    let (status, stderr) = run("observe.hml");
    assert!(status.success(), "expected one glob match: {stderr}");
}

#[test]
fn import_cycle_example_fails() {
    let (ok, stderr) = run("examples/modules/cycle_a.hml", "test-runner", b"");
    assert!(!ok, "cycle_a.hml should fail");
    assert!(stderr.contains("circular import detected"), "{stderr}");
}

#[test]
fn formerly_core_only_examples_use_the_named_core_policy() {
    for script in [
        "examples/basics/hello.hml",
        "examples/basics/factorial.hml",
        "examples/functional/closures.hml",
    ] {
        let (ok, stderr) = run(script, "core", b"");
        assert!(ok, "{script}: {stderr}");
    }
}

/// A strict check needs every leaf of `Std.String`, including
/// `byte_length`. The `core` policy is checked in `hiko-vm`'s config tests.
#[test]
fn string_example_passes_strict_check_under_the_default_policy() {
    let (ok, stderr) = run_with(
        &["check", "--strict"],
        "examples/strings/string_utils.hml",
        "software-developer-role",
        b"",
    );
    assert!(ok, "{stderr}");
}

// Exit is tested only in subprocesses with a private integrity cache.
#[cfg(all(feature = "cli-lock", feature = "loader-named-imports"))]
mod common;

#[cfg(all(feature = "cli-lock", feature = "loader-named-imports"))]
mod thin_modules {
    use std::fs;
    use std::path::PathBuf;
    use std::process::{Command, Output};

    struct Project(PathBuf);

    impl Project {
        fn new(name: &str, modules: &[&str], source: &str, policy: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("hiko-thin-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            let root = fs::canonicalize(root).unwrap();
            crate::common::write_project(&root, modules, source, policy);
            Self(root)
        }

        fn command(&self, args: &[&str]) -> Command {
            let mut command = Command::new(env!("CARGO_BIN_EXE_hiko-cli"));
            command.current_dir(&self.0).env("NO_COLOR", "1").args(args);
            command
        }

        fn hiko(&self, args: &[&str]) -> Output {
            self.command(args).output().unwrap()
        }
    }

    impl Drop for Project {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn stderr(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }

    #[cfg(all(
        feature = "builtin-env",
        feature = "builtin-system",
        feature = "builtin-testing"
    ))]
    #[test]
    fn env_lookup_distinguishes_absence_empty_invalid_and_denied() {
        let modules = &["Env", "Option", "Result", "System"];
        let source = r#"import Std.Env
import Std.Option
import Std.Result
import Std.System
val actual : Result.Result(Option.Option(String), Env.Error) = Env.get "HIKO_FIXTURE_MISSING"
val _ = case actual of Result.Ok Option.None => () | _ => System.panic "missing"
val _ = case Env.get "HIKO_FIXTURE_EMPTY" of Result.Ok (Option.Some "") => () | _ => System.panic "empty"
val _ = case Env.get "HIKO_λ.punct!" of Result.Ok (Option.Some " café ") => () | _ => System.panic "text"
fun invalid name = case Env.get name of Result.Err Env.InvalidName => () | _ => System.panic "name"
val _ = invalid ""
val _ = invalid "a=b"
val _ = invalid "bad\0name"
"#;
        let project = Project::new(
            "env-outcomes",
            modules,
            source,
            "[capabilities.env.get]\nenabled = true\n[capabilities.system.panic]\nenabled = true\n",
        );
        let output = project
            .command(&["run", "main.hml"])
            .env_clear()
            .env("HIKO_FIXTURE_EMPTY", "")
            .env("HIKO_λ.punct!", " café ")
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", stderr(&output));
        let denied = Project::new(
            "env-denied",
            modules,
            source,
            "[capabilities.system.panic]\nenabled = true\n",
        );
        let output = denied
            .command(&["run", "main.hml"])
            .env_clear()
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(
            stderr(&output).contains("builtin 'getenv' was not registered"),
            "{}",
            stderr(&output)
        );
    }

    #[cfg(all(
        unix,
        feature = "builtin-env",
        feature = "builtin-system",
        feature = "builtin-testing"
    ))]
    #[test]
    fn env_invalid_unicode_is_data_without_echoing_it() {
        use std::os::unix::ffi::OsStrExt;
        let project = Project::new(
            "env-not-utf8",
            &["Env", "Option", "Result", "System"],
            r#"import Std.Env
import Std.Result
import Std.System
val _ = case Env.get "HIKO_TEXT_BOUNDARY_TEST" of
    Result.Err Env.InvalidUnicode => ()
  | _ => System.panic "wrong classification"
"#,
            "[capabilities.env.get]\nenabled = true\n[capabilities.system.panic]\nenabled = true\n",
        );
        let output = project
            .command(&["run", "main.hml"])
            .env_clear()
            .env(
                "HIKO_TEXT_BOUNDARY_TEST",
                std::ffi::OsStr::from_bytes(b"secret\xff"),
            )
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(!stderr(&output).contains("secret"));
        assert!(!String::from_utf8_lossy(&output.stdout).contains("secret"));
    }

    #[test]
    fn check_and_run_locate_entry_but_not_nested_builtin_denials() {
        let project = Project::new("builtin-span", &[], "\n  import __Builtin.String", "");
        fs::create_dir(project.0.join("src")).unwrap();
        fs::write(
            project.0.join("src/Bad.hml"),
            "import __Builtin.String (length)",
        )
        .unwrap();
        fs::write(project.0.join("nested.hml"), "import Proj.Bad").unwrap();
        for command in ["check", "run"] {
            let entry = project.hiko(&[command, "main.hml"]);
            let msg = stderr(&entry);
            assert!(
                !entry.status.success()
                    && msg.contains("main.hml:2:3")
                    && msg.contains("`entry module` cannot import"),
                "{msg}"
            );
            let nested = project.hiko(&[command, "nested.hml"]);
            let msg = stderr(&nested);
            assert!(
                !nested.status.success()
                    && msg.contains("`Proj.Bad` cannot import")
                    && !msg.contains(".hml:"),
                "{msg}"
            );
        }
    }

    #[test]
    fn natural_positive_require_no_grants_and_format_idempotently() {
        let project = Project::new(
            "integer-domains",
            &["Natural", "Positive", "Option", "Result"],
            "import Std.Natural\nimport Std.Positive\ntype Octet=Int range 0..255\nval x:Natural=Positive.one\nval y=Natural.div x 1\nval z=case y of b in Octet => b + 1 | _ => 0\n",
            "",
        );
        for args in [
            &["fmt", "main.hml"][..],
            &["fmt", "--check", "main.hml"],
            &["check", "--strict", "main.hml"],
            &["run", "main.hml"],
        ] {
            let output = project.hiko(args);
            assert!(output.status.success(), "{args:?}: {}", stderr(&output));
        }
        let seal = project.hiko(&[
            "build-vm",
            "policy.toml",
            "--lock",
            "hiko.lock.toml",
            "--script",
            "main.hml",
            "--out",
            "sealed",
        ]);
        if !cfg!(feature = "loader-embedded") {
            let msg = stderr(&seal);
            assert!(
                !seal.status.success()
                    && msg.contains("loader-integrity-blake3 and loader-embedded"),
                "{msg}"
            );
            return;
        }
        assert!(seal.status.success(), "build-vm: {}", stderr(&seal));
        let embedded = fs::read_to_string(project.0.join("sealed/src/embedded.rs")).unwrap();
        for name in ["Natural", "Positive"] {
            assert!(embedded.contains(&format!("Std.{name}")), "{name}");
        }
    }

    #[test]
    fn natural_positive_names_cannot_be_forged_or_narrowed_implicitly() {
        for (src, diagnostic) in [
            (
                "val x = 1 val y : Positive = x",
                "Int does not fit Positive",
            ),
            (
                "import Std.Positive (type Positive)",
                "does not export type",
            ),
            (
                "signature S = sig type Natural end structure M :> S = struct type Natural = Int end",
                "reserved for a primitive",
            ),
            ("val x = natural_of_int 1", "import Std.Natural"),
            ("val x = positive_of_int 1", "import Std.Positive"),
        ] {
            let project = Project::new("integer-domain-negative", &["Positive", "Result"], src, "");
            let output = project.hiko(&["check", "main.hml"]);
            assert!(
                !output.status.success() && stderr(&output).contains(diagnostic),
                "{src}: {}",
                stderr(&output)
            );
        }
    }

    #[cfg(feature = "builtin-convert")]
    #[test]
    fn runtime_aliases_are_private_and_cannot_be_replaced_by_user_bindings() {
        for import in ["", "import __Builtin.Numeric\n"] {
            let project = Project::new(
                "runtime-alias-private",
                &[],
                &format!("{import}val stolen = numeric_int32_add"),
                "",
            );
            let output = project.hiko(&["check", "main.hml"]);
            assert!(!output.status.success(), "raw alias was accepted");
            assert!(
                stderr(&output).contains(if import.is_empty() {
                    "import Std.Int32"
                } else {
                    "import `Std.Int32`"
                }),
                "{}",
                stderr(&output)
            );
        }
        let project = Project::new(
            "runtime-alias-shadow",
            &["Result", "Int32"],
            "import Std.Result\nimport Std.Int32\n\
             val numeric_int32_add = fn (x : Int) => x\n\
             val answer = case (Int32.of_int 2, Int32.of_int 3) of (Result.Ok a, Result.Ok b) => (case Int32.add a b of Result.Ok n => Int32.to_int n | _ => 0) | _ => 0\n\
             val _ = if answer = 5 then () else let val fail = 1 / 0 in () end",
            "",
        );
        let output = project.hiko(&["run", "main.hml"]);
        assert!(output.status.success(), "{}", stderr(&output));
    }

    #[cfg(all(feature = "builtin-system", feature = "builtin-testing"))]
    #[test]
    fn system_exit_and_panic_preserve_host_and_policy_outcomes() {
        for (name, body, policy, code, message) in [
            (
                "exit",
                "System.exit 3",
                "[capabilities.system.exit]\nenabled = true",
                Some(3),
                "",
            ),
            (
                "denied-exit",
                "System.exit 3",
                "",
                None,
                "builtin 'exit' was not registered by the active policy-filtered VM",
            ),
            (
                "panic",
                "System.panic \"sentinel\"",
                "[capabilities.system.panic]\nenabled = true",
                None,
                "error: sentinel",
            ),
            (
                "denied-panic",
                "System.panic \"sentinel\"",
                "",
                None,
                "builtin 'panic' was not registered by the active policy-filtered VM",
            ),
        ] {
            let project = Project::new(
                name,
                &["System"],
                &format!("import Std.System\nval x = {body}\n"),
                policy,
            );
            let output = project.hiko(&["run", "main.hml"]);
            assert!(!output.status.success(), "{name} unexpectedly succeeded");
            if let Some(code) = code {
                assert_eq!(output.status.code(), Some(code), "{}", stderr(&output));
            } else {
                assert_ne!(output.status.code(), Some(3));
                assert!(
                    stderr(&output).contains(message),
                    "{name}: {}",
                    stderr(&output)
                );
            }
        }
        let project = Project::new(
            "import-only",
            &["System"],
            "import Std.System\nval x = 1",
            "",
        );
        let output = project.hiko(&["run", "main.hml"]);
        assert!(output.status.success(), "{}", stderr(&output));
    }

    #[cfg(all(feature = "builtin-system", feature = "builtin-testing"))]
    #[test]
    fn strict_system_import_checks_both_unused_bodies() {
        let source = "import Std.System\nval x = 1";
        for (name, policy, allowed) in [
            ("strict-system-none", "", false),
            (
                "strict-system-exit",
                "[capabilities.system.exit]\nenabled = true",
                false,
            ),
            (
                "strict-system-panic",
                "[capabilities.system.panic]\nenabled = true",
                false,
            ),
            (
                "strict-system-both",
                "[capabilities.system.exit]\nenabled = true\n[capabilities.system.panic]\nenabled = true",
                true,
            ),
        ] {
            let project = Project::new(name, &["System"], source, policy);
            let output = project.hiko(&["check", "--strict", "main.hml"]);
            assert_eq!(
                output.status.success(),
                allowed,
                "{name}: {}",
                stderr(&output)
            );
            if !allowed {
                assert!(
                    stderr(&output).contains("capabilities."),
                    "{}",
                    stderr(&output)
                );
            }
        }
    }

    #[test]
    fn strict_noun_import_checks_every_unused_leaf() {
        type NounCase = (&'static str, &'static [(&'static str, &'static str)], bool);
        let cases: &[NounCase] = &[
            (
                "Int",
                &[
                    ("int.abs", "abs_int"),
                    ("int.of_string", "string_to_int"),
                    ("int.to_string", "int_to_string"),
                ],
                cfg!(feature = "builtin-convert"),
            ),
            (
                "Float",
                &[
                    ("float.abs", "abs_float"),
                    ("float.ceil", "ceil"),
                    ("float.floor", "floor"),
                    ("float.of_int", "int_to_float"),
                    ("float.sqrt", "sqrt"),
                    ("float.to_string", "float_to_string"),
                ],
                cfg!(feature = "builtin-convert"),
            ),
            (
                "Char",
                &[
                    ("char.of_int", "int_to_char"),
                    ("char.to_int", "char_to_int"),
                ],
                cfg!(feature = "builtin-convert"),
            ),
            (
                "Word",
                &[
                    ("word.of_int", "int_to_word"),
                    ("word.to_int", "word_to_int"),
                    ("word.of_string", "string_to_word"),
                    ("word.to_string", "word_to_string"),
                ],
                cfg!(feature = "builtin-convert"),
            ),
            (
                "Path",
                &[("path.join", "path_join")],
                cfg!(feature = "builtin-path"),
            ),
        ];
        for &(module, leaves, enabled) in cases {
            if !enabled {
                continue;
            }
            // All leaves permit the import. Omitting each leaf in turn must
            // reject it, despite no public wrapper being called.
            for omitted in 0..=leaves.len() {
                let policy = leaves
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| *index != omitted)
                    .map(|(_, (key, _))| format!("[capabilities.{key}]\nenabled = true\n"))
                    .collect::<String>();
                let project = Project::new(
                    &format!("strict-{module}-{omitted}"),
                    &[module, "Result", "Ordering"],
                    &format!("import Std.{module}\nval x = 1"),
                    &policy,
                );
                let output = project.hiko(&["check", "--strict", "main.hml"]);
                assert_eq!(
                    output.status.success(),
                    omitted == leaves.len(),
                    "{module}/{omitted}: {}",
                    stderr(&output)
                );
                if omitted < leaves.len() {
                    assert!(
                        stderr(&output).contains(leaves[omitted].1),
                        "{}",
                        stderr(&output)
                    );
                }
            }
        }
    }

    #[cfg(all(
        feature = "builtin-convert",
        feature = "builtin-path",
        feature = "builtin-system",
        feature = "builtin-testing",
        feature = "builtin-stdio"
    ))]
    #[test]
    fn all_thin_module_signatures_typecheck_from_installed_sources() {
        let project = Project::new(
            "signatures",
            &[
                "Int", "Ordering", "Float", "Char", "Word", "Path", "System", "Stdio", "Testing",
                "Result", "Option",
            ],
            include_str!("../../../tests/run/test_thin_modules.hml"),
            "",
        );
        let output = project.hiko(&["check", "main.hml"]);
        assert!(output.status.success(), "{}", stderr(&output));
    }

    /// All bulk runtime probes have a hard deadline and kill AND reap on
    /// expiry; they cannot hang the test runner on a lost-wakeup regression.
    fn hiko_bounded(project: &Project, args: &[&str]) -> Output {
        use std::process::Stdio;
        use std::time::{Duration, Instant};
        let mut child = Command::new(env!("CARGO_BIN_EXE_hiko-cli"))
            .current_dir(&project.0)
            .env("NO_COLOR", "1")
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if child.try_wait().unwrap().is_some() {
                return child.wait_with_output().unwrap();
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let output = child.wait_with_output().unwrap();
                panic!(
                    "bulk probe timed out and was killed/reaped: {}",
                    stderr(&output)
                );
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[cfg(feature = "builtin-process")]
    #[test]
    fn fiber_forwarders_require_their_own_policy_leaf() {
        for (name, call, leaf, sibling, builtin) in [
            (
                "join",
                "Fiber.join (Fiber.spawn (fn () => 7))",
                "join",
                "join_or_fail",
                "await_process_result",
            ),
            (
                "join-or-fail",
                "Fiber.join_or_fail (Fiber.spawn (fn () => 7))",
                "join",
                "join_or_fail",
                "await_process_result",
            ),
            (
                "join-all",
                "Fiber.join_all []",
                "join_all",
                "join",
                "fiber_await_all",
            ),
        ] {
            for granted in [leaf, sibling] {
                let project = Project::new(
                    &format!("internal-fiber-{name}-{granted}"),
                    &["Fiber", "Either", "Result"],
                    &format!("import Std.Fiber\nval result = {call}"),
                    &format!(
                        "[capabilities.fiber.spawn]\nenabled = true\n[capabilities.fiber.{granted}]\nenabled = true\n"
                    ),
                );
                for workers in ["1", "4"] {
                    let output = hiko_bounded(&project, &["run", "--workers", workers, "main.hml"]);
                    assert_eq!(
                        output.status.success(),
                        granted == leaf,
                        "{name}/{granted}: {}",
                        stderr(&output)
                    );
                    if granted != leaf {
                        assert!(
                            stderr(&output)
                                .contains(&format!("builtin '{builtin}' was not registered")),
                            "{}",
                            stderr(&output)
                        );
                    }
                }
            }
        }
    }

    #[cfg(feature = "builtin-process")]
    #[test]
    fn bulk_only_fiber_import_and_calls_do_not_grant_individual_leaves() {
        let policy = "[capabilities.fiber.spawn]\nenabled = true\n[capabilities.fiber.join_all]\nenabled = true\n";
        let source = "import Std.Fiber\nimport Std.Result\nval result = case Fiber.all [fn () => 10, fn () => 20] of Result.Ok [10, 20] => 42 | _ => 1 / 0\nval both : Result.Result(Int * String, Fiber.Error) = Fiber.both (fn () => 3, fn () => \"different type\")\n";
        let project = Project::new(
            "fiber-bulk-only",
            &["Fiber", "Either", "Result"],
            source,
            policy,
        );
        for workers in ["1", "4"] {
            let output = hiko_bounded(&project, &["run", "--workers", workers, "main.hml"]);
            assert!(output.status.success(), "{}", stderr(&output));
        }
        // The exact same imported bodies remain subject to strict checks.
        let output = hiko_bounded(&project, &["check", "--strict", "main.hml"]);
        assert!(
            !output.status.success(),
            "strict must reject denied unused leaves"
        );
        assert!(
            stderr(&output).contains("await_process") || stderr(&output).contains("cancel"),
            "{}",
            stderr(&output)
        );
        let spawn_only = "[capabilities.fiber.spawn]\nenabled = true\n";
        for (name, call, expected, policy) in [
            (
                "no-bulk",
                "Fiber.all [fn () => 10]",
                "fiber_await_all",
                spawn_only,
            ),
            (
                "no-await",
                "Fiber.join (Fiber.spawn (fn () => 10))",
                "await_process_result",
                policy,
            ),
            (
                "no-cancel",
                "Fiber.cancel (Fiber.spawn (fn () => 10))",
                "cancel",
                policy,
            ),
            (
                "no-wait",
                "Fiber.first (fn () => 10, fn () => 20)",
                "wait_any",
                policy,
            ),
        ] {
            let project = Project::new(
                name,
                &["Fiber", "Either", "Result"],
                &format!("import Std.Fiber\nval result = {call}\n"),
                policy,
            );
            let output = hiko_bounded(&project, &["run", "main.hml"]);
            assert!(!output.status.success());
            assert!(
                stderr(&output).contains(expected),
                "{name}: {}",
                stderr(&output)
            );
        }
    }

    #[cfg(all(feature = "builtin-process", feature = "builtin-testing"))]
    #[test]
    fn bulk_ceiling_does_not_change_any_and_all_checks_before_first_spawn() {
        let limits = "[limits]\nmax_fuel = 1000000000\nmax_heap = 2000000\nmax_host_work = 100000000\nmax_live_processes = 20000\nmax_spawns = 10001\nmax_join_group_bytes = 0\n";
        let leaves = "[capabilities.fiber.spawn]\nenabled = true\n[capabilities.fiber.join_or_fail]\nenabled = true\n[capabilities.fiber.join]\nenabled = true\n[capabilities.fiber.cancel]\nenabled = true\n[capabilities.fiber.wait_any]\nenabled = true\n[capabilities.system.panic]\nenabled = true\n";
        let build = "import Std.Fiber\nimport Std.Result\nimport Std.System\nfun build n acc = if n = 0 then acc else build (n - 1) ((fn () => 1) :: acc)\n";
        // No bulk grant, and zero group bytes: any retains its old policy.
        let project = Project::new(
            "fiber-any-10001",
            &["Fiber", "Either", "Result", "System"],
            &format!(
                "{build}val result = case Fiber.any (build 10001 []) of Result.Ok 1 => 42 | _ => System.panic \"any failed\"\n"
            ),
            &format!("{limits}{leaves}"),
        );
        let output = hiko_bounded(&project, &["run", "--workers", "1", "main.hml"]);
        assert!(
            output.status.success(),
            "any must not inherit bulk ceiling: {}",
            stderr(&output)
        );
        // Even with zero spawn allowance, oversized all fails on the bulk
        // input precheck before invoking spawn or reserving a group.
        let project = Project::new(
            "fiber-all-10001",
            &["Fiber", "Either", "Result", "System"],
            &format!(
                "{build}val result = case Fiber.all (build 10001 []) of Result.Err (Fiber.InvalidCount n) => if n = 10001 then 42 else 0 | _ => System.panic \"expected exact invalid count\"\n"
            ),
            &format!(
                "{}{}[capabilities.fiber.join_all]\nenabled = true\n",
                limits.replace("max_spawns = 10001", "max_spawns = 0"),
                leaves
            ),
        );
        let output = hiko_bounded(&project, &["run", "--workers", "1", "main.hml"]);
        assert!(
            output.status.success(),
            "bad bulk precheck: {}",
            stderr(&output)
        );
        // The exact boundary is accepted when the independent group policy
        // and existing spawn/work/heap policies all permit it.
        let project = Project::new(
            "fiber-all-10000",
            &["Fiber", "Either", "Result", "System"],
            &format!(
                "{build}fun count xs n = case xs of [] => n | _ :: rest => count rest (n + 1)\nval result = case Fiber.all (build 10000 []) of Result.Ok values => if count values 0 = 10000 then 42 else System.panic \"length\" | _ => System.panic \"all failed\"\n"
            ),
            &format!(
                "{}{}[capabilities.fiber.join_all]\nenabled = true\n",
                limits.replace(
                    "max_join_group_bytes = 0",
                    "max_join_group_bytes = 67108864"
                ),
                leaves
            ),
        );
        let output = hiko_bounded(&project, &["run", "--workers", "1", "main.hml"]);
        assert!(
            output.status.success(),
            "exact bulk boundary rejected: {}",
            stderr(&output)
        );
    }

    #[cfg(all(
        feature = "builtin-process",
        feature = "builtin-testing",
        feature = "builtin-convert"
    ))]
    #[test]
    fn strict_fiber_registration_checks_every_leaf_including_bulk() {
        let leaves = [
            ("fiber.spawn", "spawn"),
            ("fiber.join_or_fail", "await_process"),
            ("fiber.join", "await_process_result"),
            ("fiber.cancel", "cancel"),
            ("fiber.wait_any", "wait_any"),
            ("fiber.join_all", "fiber_await_all"),
            ("system.panic", "panic"),
            ("int.abs", "abs_int"),
            ("int.of_string", "string_to_int"),
            ("int.to_string", "int_to_string"),
        ];
        for omitted in 0..=leaves.len() {
            let policy = leaves
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != omitted)
                .map(|(_, (leaf, _))| format!("[capabilities.{leaf}]\nenabled = true\n"))
                .collect::<String>();
            let project = Project::new(
                &format!("strict-fiber-{omitted}"),
                &["Fiber", "Either", "Result"],
                "import Std.Fiber\nval x = 1",
                &policy,
            );
            let output = hiko_bounded(&project, &["check", "--strict", "main.hml"]);
            assert_eq!(
                output.status.success(),
                omitted == leaves.len(),
                "{omitted}: {}",
                stderr(&output)
            );
            if omitted < leaves.len() {
                assert!(
                    stderr(&output).contains(leaves[omitted].1),
                    "{}",
                    stderr(&output)
                );
            }
        }
    }

    #[test]
    fn system_import_requires_both_cargo_features() {
        if !cfg!(feature = "builtin-system") || !cfg!(feature = "builtin-testing") {
            let project = Project::new(
                "missing-system-feature",
                &["System"],
                "import Std.System\nval x = 1",
                "[capabilities.system.exit]\nenabled = true\n[capabilities.system.panic]\nenabled = true",
            );
            let output = project.hiko(&["run", "main.hml"]);
            let message = stderr(&output);
            let missing = if !cfg!(feature = "builtin-system") {
                "builtin-system"
            } else {
                "builtin-testing"
            };
            assert!(!output.status.success());
            assert!(
                message.contains("not available in this build") && message.contains(missing),
                "{message}"
            );
        }
    }
}
