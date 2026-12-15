//! Direct and threaded Filesystem.read_text outcomes.
use std::path::{Path, PathBuf};

use super::temp_path;
use crate::threaded::ThreadedRuntime;
use crate::vm::VM;

/// Where a builtin runs: inline in the VM, or as an async I/O request.
#[derive(Clone, Copy, Debug)]
enum ReadPath {
    Direct,
    Async,
}

#[derive(Debug)]
struct ReadRun {
    output: Vec<String>,
    failure: Option<String>,
    io_bytes: u64,
}

/// `show path` prints the outcome of `Filesystem.read_text path`.
const SHOW_READ: &str = "import Std.Filesystem\n\
    import Std.Int\n\
    import Std.Result\n\
    import Std.Stdio\n\
    fun show path =\n\
      Stdio.println (\n\
        case Filesystem.run (fn () => Filesystem.read_text path) of\n\
            Result.Ok text => \"Ok \" ^ text\n\
          | Result.Err (Filesystem.Io Filesystem.NotFound) => \"Err NotFound\"\n\
          | Result.Err (Filesystem.Io Filesystem.PermissionDenied) => \"Err PermissionDenied\"\n\
          | Result.Err (Filesystem.InvalidUtf8 offset) => \"Err InvalidUtf8 \" ^ Int.to_string offset\n\
          | Result.Err _ => \"unexpected failure\")\n";

/// Run `body` after [`SHOW_READ`] on one path, optionally under a
/// filesystem root and an I/O budget.
fn run_read(path: ReadPath, body: &str, root: Option<&Path>, max_io_bytes: Option<u64>) -> ReadRun {
    let program = crate::test_support::compile_source_hermetic(&format!("{SHOW_READ}{body}"));
    let mut vm = VM::new(program);
    vm.enable_output_capture();
    if let Some(root) = root {
        vm.set_fs_root(root.to_string_lossy().to_string());
    }
    if let Some(max) = max_io_bytes {
        vm.set_max_io_bytes(max);
    }
    run_read_vm(path, vm)
}

fn run_read_vm(path: ReadPath, mut vm: VM) -> ReadRun {
    match path {
        ReadPath::Direct => {
            let failure = vm.run().err().map(|e| e.message);
            ReadRun {
                output: vm.get_output().to_vec(),
                failure,
                io_bytes: vm.io_bytes_used(),
            }
        }
        ReadPath::Async => {
            let runtime = ThreadedRuntime::new(1);
            let pid = runtime.spawn_root_vm(vm);
            runtime.run_to_completion().unwrap();
            let io_bytes = runtime
                .table
                .processes()
                .get(&pid)
                .expect("root process")
                .vm
                .io_bytes_used();
            ReadRun {
                output: runtime.table.get_output(pid),
                failure: runtime.failure(pid).map(|failure| failure.to_string()),
                io_bytes,
            }
        }
    }
}

/// Both paths, which must agree. The byte counts are compared only for a
/// run that does not stop: the async path also charges a stop message.
fn run_read_both(body: &str, root: Option<&Path>, max_io_bytes: Option<u64>) -> ReadRun {
    let direct = run_read(ReadPath::Direct, body, root, max_io_bytes);
    let threaded = run_read(ReadPath::Async, body, root, max_io_bytes);
    let comparable = |run: &ReadRun| {
        (
            run.output.clone(),
            run.failure.is_some(),
            run.failure.is_none().then_some(run.io_bytes),
        )
    };
    assert_eq!(
        comparable(&direct),
        comparable(&threaded),
        "direct {direct:?}\nasync {threaded:?}"
    );
    direct
}

/// Bytes read plus bytes printed: output counts against the I/O budget too.
fn read_and_printed(read: u64, output: &[String]) -> u64 {
    read + output.iter().map(|line| line.len() as u64).sum::<u64>()
}

/// A directory with `ok.txt` ("hello") and `bad.txt` (invalid UTF-8 at 2).
fn read_fixture(name: &str) -> PathBuf {
    let root = temp_path(name);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("ok.txt"), "hello").unwrap();
    std::fs::write(root.join("bad.txt"), b"ab\xffcd").unwrap();
    root
}

#[test]
fn read_text_outcomes_agree_on_both_paths_with_and_without_a_root() {
    let root = read_fixture("read-outcomes");
    let expected = vec![
        "Ok hello\n".to_string(),
        "Err NotFound\n".to_string(),
        "Err InvalidUtf8 2\n".to_string(),
    ];
    // No policy: absolute paths go straight to the OS.
    let p = |name: &str| root.join(name).to_string_lossy().to_string();
    let body = format!(
        "val _ = show {:?}\nval _ = show {:?}\nval _ = show {:?}\n",
        p("ok.txt"),
        p("missing.txt"),
        p("bad.txt")
    );
    let run = run_read_both(&body, None, None);
    let io_bytes = read_and_printed(10, &expected);
    assert_eq!(
        (run.output, run.failure, run.io_bytes),
        (expected.clone(), None, io_bytes)
    );
    // Under a root: relative paths beneath it.
    let body = "val _ = show \"ok.txt\"\nval _ = show \"missing.txt\"\nval _ = show \"bad.txt\"\n";
    let run = run_read_both(body, Some(&root), None);
    // The invalid file's 5 bytes are charged even though the script gets Err.
    assert_eq!(
        (run.output, run.failure, run.io_bytes),
        (expected, None, io_bytes)
    );
    let _ = std::fs::remove_dir_all(root);
}

/// The same malformed file, admitted and over budget, on both paths: the
/// result and the charge.
#[test]
fn invalid_utf8_is_charged_on_both_paths() {
    let root = read_fixture("read-charge");
    let body = "val _ = show \"bad.txt\"\n";
    let printed = "Err InvalidUtf8 2\n";
    // Admitted: exactly enough budget for the 5 bytes read and the line printed.
    let budget = 5 + printed.len() as u64;
    let run = run_read_both(body, Some(&root), Some(budget));
    assert_eq!(
        (run.output, run.failure, run.io_bytes),
        (vec![printed.to_string()], None, budget)
    );
    // Over budget: the budget caps the read itself, so no outcome is built,
    // and the charge stays in budget. The async path also charges the stop
    // message, which can be what trips.
    for path in [ReadPath::Direct, ReadPath::Async] {
        let run = run_read(path, body, Some(&root), Some(4));
        assert!(run.output.is_empty(), "{path:?}: {run:?}");
        assert!(run.io_bytes <= 4, "{path:?}: {run:?}");
        let failure = run.failure.unwrap_or_default();
        assert!(
            failure.contains("max_io_bytes") || failure.contains("io limit exceeded"),
            "{path:?}: {failure}"
        );
    }
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn read_text_honors_preopen_failures_in_folder_order() {
    let root = read_fixture("read-preopen");
    let refused = root.join("loop");
    std::os::unix::fs::symlink("loop", &refused).unwrap();
    let empty = root.join("empty");
    std::fs::create_dir(&empty).unwrap();
    let program = crate::test_support::compile_source_hermetic(&format!(
        "{SHOW_READ}val _ = show \"ok.txt\"\n"
    ));
    for path in [ReadPath::Direct, ReadPath::Async] {
        let run = |folders: &[&Path]| {
            let mut vm = VM::new(program.clone());
            vm.enable_output_capture();
            let folders = folders
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            vm.set_fs_builtin_folders([("read_file".into(), folders)].into());
            run_read_vm(path, vm)
        };
        for result in [run(&[&refused, &root]), run(&[&empty, &refused, &root])] {
            assert!(
                result
                    .failure
                    .as_deref()
                    .is_some_and(|e| e.contains("preopen")),
                "{path:?}: {result:?}"
            );
            assert!(result.output.is_empty());
        }
        // Proven misses can advance; a later refusal cannot mask a success.
        let result = run(&[&root.join("missing"), &empty, &root, &refused]);
        assert!(result.failure.is_none(), "{path:?}: {result:?}");
        assert_eq!(result.output, ["Ok hello\n"]);
    }
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn sandbox_denials_stop_the_script_on_both_paths() {
    let root = read_fixture("read-sandbox");
    let outside = temp_path("read-sandbox-outside.txt");
    std::fs::write(&outside, "secret").unwrap();
    std::os::unix::fs::symlink(&outside, root.join("escape.txt")).unwrap();
    for body in [
        // Outside the root: refused before any I/O.
        format!("val _ = show {:?}\n", outside.to_string_lossy()),
        // Inside the root, but a symlink leads out: refused by cap-std.
        "val _ = show \"escape.txt\"\n".to_string(),
    ] {
        for path in [ReadPath::Direct, ReadPath::Async] {
            let run = run_read(path, &body, Some(&root), None);
            assert!(run.output.is_empty(), "{path:?} {body}: {run:?}");
            assert!(run.failure.is_some(), "{path:?} {body}: {run:?}");
        }
    }
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_file(outside);
}

#[cfg(unix)]
#[test]
fn an_os_refusal_is_data_only_without_a_sandbox() {
    use std::os::unix::fs::PermissionsExt;
    let root = read_fixture("read-refused");
    let locked = root.join("locked.txt");
    std::fs::write(&locked, "private").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&locked).is_ok() {
        // Running as a superuser: the OS does not refuse.
        let _ = std::fs::remove_dir_all(root);
        return;
    }
    let run = run_read_both(
        &format!("val _ = show {:?}\n", locked.to_string_lossy()),
        None,
        None,
    );
    assert_eq!(run.output, vec!["Err PermissionDenied\n".to_string()]);
    // Under a policy the same refusal may come from the sandbox: it stops.
    let run = run_read_both("val _ = show \"locked.txt\"\n", Some(&root), None);
    assert!(run.output.is_empty() && run.failure.is_some(), "{run:?}");
    let _ = std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o600));
    let _ = std::fs::remove_dir_all(root);
}
