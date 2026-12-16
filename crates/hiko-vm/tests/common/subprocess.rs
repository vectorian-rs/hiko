use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn isolated(check: impl Fn()) {
    isolated_cases(&[()], |()| check());
}

// A stack overflow aborts the process. Re-exec just this test for each case.
// Only the parent iterates: a child must execute exactly one valid case.
pub fn isolated_cases<T: Copy + std::fmt::Debug>(cases: &[T], check: impl Fn(T)) {
    const KEY: &str = "HIKO_ISOLATED_CASE";
    assert!(!cases.is_empty());
    let thread = std::thread::current();
    let name = thread.name().unwrap();
    let args = ["--exact", name, "--nocapture"];
    if let Some(selector) = std::env::var_os(KEY) {
        assert!(std::env::args_os().skip(1).eq(args), "unexpected {KEY}");
        let selector = selector.to_str().unwrap();
        let (test, index) = selector.rsplit_once(':').expect("invalid child selector");
        assert_eq!(test, name, "unexpected {KEY}");
        check(cases[index.parse::<usize>().unwrap()]);
        println!("completed {selector}");
        return;
    }
    for (index, case) in cases.iter().enumerate() {
        let selector = format!("{name}:{index}");
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(args)
            .env(KEY, &selector)
            .env("RUST_MIN_STACK", "2097152")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        // Drain while polling so a full pipe cannot stall the child.
        let stdout = child.stdout.take().unwrap();
        let reader = std::thread::spawn(move || std::io::read_to_string(stdout).unwrap());
        let deadline = Instant::now() + Duration::from_secs(30);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                child.wait().unwrap();
                panic!("{name} {case:?} timed out");
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let stdout = reader.join().unwrap();
        assert!(
            status.success() && stdout.contains(&format!("completed {selector}\n")),
            "{name} {case:?}: {status}\n{stdout}"
        );
    }
}
