//! Run a previously authorized command. The caller retains the executable
//! pin for the entire call and owns the deadline and cancellation state.
use crate::io::{ReadFailure, ReadLimit, read_counted};
use hiko_builtin_meta::{ExecError, ExecIoKind, ExecOffset, ExecStatus, ExecStream};
use std::sync::{atomic::AtomicU64, mpsc};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct Output {
    pub status: ExecStatus,
    pub stdout: String,
    pub stderr: String,
}

pub type Completion<T = Output> = Result<(Result<T, ExecError>, u64), String>;

#[derive(Debug)]
pub struct RawOutput {
    pub status: ExecStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

pub struct CommandSpec<'a> {
    pub path: &'a std::path::Path,
    pub display_command: &'a str,
    pub args: &'a [String],
    pub deadline: Instant,
    pub output_limit: ReadLimit,
    pub output_bytes: &'a AtomicU64,
}

pub fn execute(
    exec: CommandSpec<'_>,
    check: impl Fn() -> Result<(), String>,
    started: impl FnOnce(u32),
) -> Completion {
    let (result, bytes) = execute_raw(exec, check, started)?;
    Ok((
        result.and_then(|out| exec_output(out.status, out.stdout, out.stderr)),
        bytes,
    ))
}

/// Drain and account both pipes before the caller interprets the exit status
/// and decides which streams are text payloads.
pub fn execute_raw(
    exec: CommandSpec<'_>,
    check: impl Fn() -> Result<(), String>,
    started: impl FnOnce(u32),
) -> Completion<RawOutput> {
    use std::process::{Command, Stdio};
    let deadline = exec.deadline;
    check()?;
    let mut command = Command::new(exec.path);
    command
        .args(exec.args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.arg0(exec.display_command);
        command.process_group(0);
    }

    // The guard lives inside the scope closure: on error/panic it kills
    // the group before the scope waits for its output reader threads.
    struct ChildGuard {
        child: std::process::Child,
        reaped: bool,
    }
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            if !self.reaped {
                kill_exec_child(&mut self.child);
            }
        }
    }
    std::thread::scope(|scope| {
        let child = match command.spawn() {
            Ok(child) => child,
            Err(e) => return exec_failure(e, ExecError::Spawn, 0),
        };
        let mut guard = ChildGuard {
            child,
            reaped: false,
        };
        started(guard.child.id());
        let (tx, rx) = mpsc::channel();
        for (stream, is_stdout) in [("stdout", true), ("stderr", false)] {
            let tx = tx.clone();
            let pipe: Box<dyn std::io::Read + Send> = if is_stdout {
                Box::new(guard.child.stdout.take().expect("stdout is piped"))
            } else {
                Box::new(guard.child.stderr.take().expect("stderr is piped"))
            };
            scope.spawn(move || {
                // Both readers finish before the scoped job returns, even if the
                // first failure makes the receiver stop listening.
                let result = read_exec_pipe(pipe, exec.output_limit, stream);
                let count = match &result {
                    Ok((_, count)) => *count,
                    Err(e) => e.io_bytes,
                };
                exec.output_bytes
                    .fetch_add(count, std::sync::atomic::Ordering::Relaxed);
                let _ = tx.send((is_stdout, result));
            });
        }
        drop(tx);
        let mut bytes = 0;
        let mut stdout = None;
        let mut stderr = None;
        while stdout.is_none() || stderr.is_none() {
            check()?;
            let left = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left.min(Duration::from_millis(10))) {
                Ok((is_stdout, Ok((text, count)))) => {
                    bytes += count;
                    // A failed pipe cannot be drained. Stop the child before
                    // joining readers, but still account the other prefix.
                    if text.is_err() && !guard.reaped {
                        kill_exec_child(&mut guard.child);
                        guard.reaped = true;
                    }
                    if is_stdout {
                        stdout = Some(text);
                    } else {
                        stderr = Some(text);
                    }
                }
                Ok((_, Err(err))) => return Err(err.message),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("exec: output reader thread panicked".into());
                }
            }
        }
        let (stdout, stderr) = match (stdout.unwrap(), stderr.unwrap()) {
            (Ok(out), Ok(err)) => (out, err),
            (Err(cause), _) | (_, Err(cause)) => {
                return Ok((Err(cause), bytes));
            }
        };
        let status = loop {
            check()?;
            match guard.child.try_wait() {
                Err(e) => return exec_failure(e, ExecError::Io, bytes),
                Ok(Some(status)) => {
                    guard.reaped = true;
                    break status;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            }
        };
        let status = match status.code() {
            Some(code) => ExecStatus::Exited(i64::from(code)),
            None => {
                #[cfg(unix)]
                let signal = std::os::unix::process::ExitStatusExt::signal(&status).map(i64::from);
                #[cfg(not(unix))]
                let signal = None;
                ExecStatus::Signalled(signal)
            }
        };
        Ok((
            Ok(RawOutput {
                status,
                stdout,
                stderr,
            }),
            bytes,
        ))
    })
}

fn exec_failure(
    error: std::io::Error,
    case: fn(ExecIoKind) -> ExecError,
    bytes: u64,
) -> Completion<RawOutput> {
    let kind = ExecIoKind::operational(error.kind()).ok_or_else(|| format!("exec: {error}"))?;
    Ok((Err(case(kind)), bytes))
}

fn exec_output(status: ExecStatus, stdout: Vec<u8>, stderr: Vec<u8>) -> Result<Output, ExecError> {
    let text = |bytes, stream| {
        crate::io::decode_utf8(bytes)
            .map_err(|offset| ExecError::InvalidUtf8(ExecOffset { stream, offset }))
    };
    Ok(Output {
        status,
        stdout: text(stdout, ExecStream::Stdout)?,
        stderr: text(stderr, ExecStream::Stderr)?,
    })
}

type PipeResult = Result<(Result<Vec<u8>, ExecError>, u64), ReadFailure>;
fn read_exec_pipe<R: std::io::Read>(reader: R, limit: ReadLimit, stream: &str) -> PipeResult {
    let context = format!("exec: {stream}");
    let (result, count) = read_counted(reader, limit, &context)?;
    let result = match result {
        Ok(data) => Ok(data),
        Err(e) => Err(ExecError::Io(
            ExecIoKind::operational(e.kind()).ok_or_else(|| ReadFailure {
                message: format!("{context}: {e}"),
                io_bytes: count,
            })?,
        )),
    };
    Ok((result, count))
}

/// Kill an `exec` child and every process in its process group.
///
/// Must be called before the child is reaped: while the group leader is
/// unreaped its pid, and so the group id, cannot be reused by another process.
fn kill_exec_child(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        use rustix::process::{Pid, Signal, kill_process_group};
        // The child leads its own group (`process_group(0)`), so its pid is
        // the group id.
        kill_process_group(Pid::from_child(child), Signal::KILL).ok();
    }
    child.kill().ok();
    child.wait().ok();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, Read};
    const LIMIT_3: ReadLimit = ReadLimit {
        max_bytes: 3,
        limit_name: "max_exec_output_bytes",
    };

    #[test]
    fn operational_failures_retain_stream_offset_and_transfer_count() {
        for (out, err, stream) in [
            (vec![1, 255], vec![], ExecStream::Stdout),
            (vec![], vec![1, 255], ExecStream::Stderr),
        ] {
            let error = exec_output(ExecStatus::Exited(7), out, err).unwrap_err();
            assert_eq!(
                error,
                ExecError::InvalidUtf8(ExecOffset { stream, offset: 1 })
            );
        }
        for (case, bytes) in [
            (ExecError::Spawn as fn(ExecIoKind) -> ExecError, 0),
            (ExecError::Io, 7),
        ] {
            let (value, count) =
                exec_failure(io::ErrorKind::PermissionDenied.into(), case, bytes).unwrap();
            assert_eq!(count, bytes);
            assert_eq!(value.unwrap_err(), case(ExecIoKind::PermissionDenied));
            assert!(exec_failure(io::Error::other("unknown"), case, bytes).is_err());
        }
    }

    #[test]
    fn read_exec_pipe_rejects_output_over_limit() {
        let err = read_exec_pipe(std::io::Cursor::new("abcd"), LIMIT_3, "stdout").unwrap_err();
        assert_eq!(
            err.message,
            "exec: stdout: result exceeds max_exec_output_bytes (3 bytes)"
        );
    }

    #[test]
    fn failed_pipe_retains_prefix() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
        }
        assert_eq!(
            read_exec_pipe((&b"ab"[..]).chain(Broken), LIMIT_3, "stdout").unwrap(),
            (Err(ExecError::Io(ExecIoKind::Other)), 2)
        );
    }

    #[test]
    fn read_exec_pipe_allows_output_at_limit() {
        let text = read_exec_pipe(std::io::Cursor::new("abc"), LIMIT_3, "stdout").unwrap();
        assert_eq!(text, (Ok(b"abc".to_vec()), 3));
    }
}
