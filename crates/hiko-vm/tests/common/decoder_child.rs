use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

// A stack overflow aborts the process. Re-exec just this test, and don't
// mistake an empty --exact selection or early exit for a successful probe.
pub fn isolated(case: &str, check: impl FnOnce()) {
    const KEY: &str = "HIKO_DECODER_CASE";
    if let Ok(selected) = std::env::var(KEY) {
        if selected == case {
            check();
            println!("completed decoder case {case}");
        }
        return;
    }
    let thread = std::thread::current();
    let name = thread.name().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(KEY, case)
        .env("RUST_MIN_STACK", "2097152")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            child.wait().unwrap();
            panic!("{name} {case} timed out");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains(&format!("completed decoder case {case}\n")),
        "{name} {case}: {}\n{stdout}",
        output.status
    );
}
