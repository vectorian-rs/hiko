//! GitHub issue builtins for Hiko, as an extension.
//!
//! The builtins shell out to the `gh` CLI, which must be installed and
//! authenticated. The run config turns the extension on and lists, per
//! operation, the repositories it may touch:
//!
//! ```toml
//! [extensions.github]
//! create = ["vectorian-rs/hiko"]
//! view = ["vectorian-rs/hiko"]
//! update = []
//! list = ["vectorian-rs/hiko"]
//! ```
//!
//! An operation without a list may not touch any repository. Scripts use the
//! `Github.Issue` module for typed results and ordered updates.

use hiko_builtin_meta::{ExecError, ExecStatus};
use hiko_std_native::exec::{self, CommandSpec};
use hiko_vm::extension::{
    AsyncBuiltinFn, AsyncJob,
    provider::{JobContext, Reservation},
};
use hiko_vm::sendable::SendableValue as S;
use std::sync::Arc;

use hiko_builtin_meta::BuiltinTypeSignature;
use hiko_vm::extension::{Extension, ExtensionBuiltin, ExtensionFn, ExtensionState};
use hiko_vm::heap::Heap;
use hiko_vm::value::{HeapObject, Value};
use serde::Deserialize;
use std::time::Instant;

hiko_vm::export_provider!(GITHUB_EXPORT, GITHUB, validate_config, []);

/// The extension, to link into a host and pass to
/// `RunConfig::build_vm_with_extensions`.
pub static GITHUB: Extension = Extension {
    name: "github",
    types: &[],
    builtins: &[
        builtin(
            "github_issue_create",
            hiko_vm::extension::provider::GITHUB_ISSUE_CREATE,
            issue_create,
        ),
        builtin(
            "github_issue_view",
            hiko_vm::extension::provider::GITHUB_ISSUE_VIEW,
            issue_view,
        ),
        builtin(
            "github_issue_update",
            hiko_vm::extension::provider::GITHUB_ISSUE_UPDATE,
            issue_update,
        ),
        builtin(
            "github_issue_list",
            hiko_vm::extension::provider::GITHUB_ISSUE_LIST,
            issue_list,
        ),
    ],
    modules: &[("Github.Issue", include_str!("Issue.hml"))],
    requires: &["Std.Result", "Std.List", "Std.Option"],
    configure,
};

const fn builtin(name: &'static str, ty: &'static str, func: AsyncBuiltinFn) -> ExtensionBuiltin {
    ExtensionBuiltin {
        name,
        signature: BuiltinTypeSignature { vars: &[], ty },
        func: ExtensionFn::Async(func),
    }
}

/// Repositories each operation may use, from `[extensions.github]`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    #[serde(default)]
    create: Vec<String>,
    #[serde(default)]
    view: Vec<String>,
    #[serde(default)]
    update: Vec<String>,
    #[serde(default)]
    list: Vec<String>,
}

fn parse_policy(table: &toml::Value) -> Result<Policy, String> {
    table.clone().try_into().map_err(|e| e.to_string())
}

/// Validate inventory policy without initializing provider state.
pub fn validate_config(table: &toml::Value) -> Result<(), String> {
    parse_policy(table).map(drop)
}

fn configure(table: &toml::Value) -> Result<ExtensionState, String> {
    Ok(Arc::new(parse_policy(table)?))
}

/// Fail unless the run config lets `builtin` use `repo`.
fn check_repo(heap: &Heap, builtin: &str, repo: &str) -> Result<(), String> {
    let policy = heap
        .extension_state::<Policy>("github")
        .ok_or_else(|| format!("{builtin}: the github extension is not configured"))?;
    let allowed = match builtin {
        "github_issue_create" => &policy.create,
        "github_issue_view" => &policy.view,
        "github_issue_update" => &policy.update,
        _ => &policy.list,
    };
    if allowed.iter().any(|r| r == repo) {
        Ok(())
    } else {
        Err(format!("{builtin}: repo is not in the allowed repos"))
    }
}

fn tuple_fields(
    args: &[Value],
    heap: &Heap,
    name: &str,
    arity: usize,
) -> Result<Vec<Value>, String> {
    match args.first() {
        Some(Value::Heap(r)) => match heap.get(*r) {
            Ok(HeapObject::Tuple(t)) if t.len() == arity => Ok(t.to_vec()),
            _ => Err(format!("{name}: expected a tuple of arity {arity}")),
        },
        _ => Err(format!("{name}: expected a tuple argument")),
    }
}

fn text(heap: &mut Heap, value: Value) -> Result<Arc<str>, String> {
    let Value::Heap(r) = value else {
        return Err("expected string".into());
    };
    let Ok(HeapObject::String(s)) = heap.get(r) else {
        return Err("expected string".into());
    };
    let s = s.clone();
    heap.charge_host_work(s.len() as u64)?;
    Ok(s)
}

fn failure(kind: i64, detail: i64, completed: i64) -> S {
    S::Data {
        tag: hiko_builtin_meta::RESULT_ERR_TAG,
        fields: vec![S::Tuple(vec![
            S::Int(kind),
            S::Int(detail),
            S::Int(completed),
        ])],
    }
}
fn invalid() -> AsyncJob {
    Box::new(|_| Ok(failure(0, 0, 0)))
}

// Hold argv storage through cancellation or the last command, including
// copies of the repository name for each separate edit.
fn argv_storage(heap: &mut Heap, args: &[&str]) -> Result<Reservation, String> {
    let size = args
        .iter()
        .try_fold(512_u64, |size, s| size.checked_add(s.len() as u64))
        .ok_or("GitHub argument size overflow")?;
    Reservation::prepare(heap, size)
}
const FIELDS: &str = "number,title,state,url";
fn view(repo: &str, n: i64) -> Vec<String> {
    vec![
        "issue".into(),
        "view".into(),
        n.to_string(),
        "--repo".into(),
        repo.into(),
        "--json".into(),
        FIELDS.into(),
    ]
}
fn issue_create(args: &[Value], heap: &mut Heap) -> Result<AsyncJob, String> {
    let name = "github_issue_create";
    let f = tuple_fields(args, heap, name, 3)?;
    let repo = text(heap, f[0])?;
    check_repo(heap, name, &repo)?;
    let title = text(heap, f[1])?;
    let body = text(heap, f[2])?;
    if title.is_empty() {
        return Ok(invalid());
    }
    let storage = vec![argv_storage(heap, &[&repo, &title, &body])?];
    prepare(
        heap,
        storage,
        vec![vec![
            "issue".into(),
            "create".into(),
            "--repo".into(),
            repo.to_string(),
            "--title".into(),
            title.to_string(),
            "--body".into(),
            body.to_string(),
        ]],
    )
}
fn issue_list(args: &[Value], heap: &mut Heap) -> Result<AsyncJob, String> {
    let repo = text(heap, args[0])?;
    check_repo(heap, "github_issue_list", &repo)?;
    let storage = vec![argv_storage(heap, &[&repo])?];
    prepare(
        heap,
        storage,
        vec![
            vec![
                "issue", "list", "--repo", &repo, "--state", "open", "--limit", "100", "--json",
                FIELDS,
            ]
            .into_iter()
            .map(String::from)
            .collect(),
        ],
    )
}
fn issue_view(args: &[Value], heap: &mut Heap) -> Result<AsyncJob, String> {
    let name = "github_issue_view";
    let f = tuple_fields(args, heap, name, 2)?;
    let repo = text(heap, f[0])?;
    check_repo(heap, name, &repo)?;
    let Value::Int(n) = f[1] else {
        return Err("invalid issue number type".into());
    };
    if n <= 0 {
        return Ok(invalid());
    }
    let storage = vec![argv_storage(heap, &[&repo])?];
    prepare(heap, storage, vec![view(&repo, n)])
}
fn issue_update(args: &[Value], heap: &mut Heap) -> Result<AsyncJob, String> {
    let name = "github_issue_update";
    let f = tuple_fields(args, heap, name, 3)?;
    let repo = text(heap, f[0])?;
    check_repo(heap, name, &repo)?;
    let Value::Int(n) = f[1] else {
        return Err("invalid issue number type".into());
    };
    if n <= 0 {
        return Ok(invalid());
    }
    let mut storage = vec![argv_storage(heap, &[&repo])?];
    let mut steps = Vec::new();
    let mut list = f[2];
    loop {
        heap.charge_host_work(1)?;
        let Value::Heap(r) = list else {
            return Err("invalid action list".into());
        };
        let Ok(HeapObject::Data { tag, fields }) = heap.get(r) else {
            return Err("invalid action list".into());
        };
        if *tag == 0 && fields.is_empty() {
            break;
        }
        if *tag != 1 || fields.len() != 2 {
            return Err("invalid action list".into());
        }
        list = fields[1];
        let pair = tuple_fields(&[fields[0]], heap, name, 2)?;
        let Value::Int(code) = pair[0] else {
            return Err("invalid action tag".into());
        };
        let arg = text(heap, pair[1])?;
        let op = match code {
            0..=3 if code == 1 || !arg.is_empty() => "edit",
            4 if arg.is_empty() => "close",
            5 if arg.is_empty() => "reopen",
            _ => return Ok(invalid()),
        };
        storage
            .try_reserve(1)
            .map_err(|_| "action storage exhausted")?;
        storage.push(argv_storage(heap, &[&repo, &arg])?);
        let mut step = vec![
            "issue".into(),
            op.into(),
            n.to_string(),
            "--repo".into(),
            repo.to_string(),
        ];
        if op == "edit" {
            let flag = ["--title", "--body", "--add-label", "--remove-label"][code as usize];
            step.extend([flag.into(), arg.to_string()]);
        }
        steps
            .try_reserve(1)
            .map_err(|_| "action storage exhausted")?;
        steps.push(step);
    }
    steps
        .try_reserve(1)
        .map_err(|_| "action storage exhausted")?;
    steps.push(view(&repo, n));
    prepare(heap, storage, steps)
}

fn prepare(
    heap: &Heap,
    storage: Vec<Reservation>,
    steps: Vec<Vec<String>>,
) -> Result<AsyncJob, String> {
    if steps.iter().flatten().any(|arg| arg.contains('\0')) {
        return Ok(invalid());
    }
    let limit = heap.exec_output_limit();
    let deadline = Instant::now()
        .checked_add(heap.io_limits().exec_timeout)
        .ok_or("invalid exec deadline")?;
    Ok(Box::new(move |ctx| {
        let _storage = storage;
        run(ctx, &steps, |args| {
            let bytes = std::sync::atomic::AtomicU64::new(0);
            let result = exec::execute_raw(
                CommandSpec {
                    path: "gh".as_ref(),
                    display_command: "gh",
                    args,
                    deadline,
                    output_limit: ctx.output_limit(limit),
                    output_bytes: &bytes,
                },
                || ctx.check(),
                |_| {},
            );
            ctx.transferred(bytes.into_inner())?;
            result.map(|(out, _)| out)
        })
    }))
}
fn run(
    ctx: &JobContext,
    steps: &[Vec<String>],
    mut execute: impl FnMut(&[String]) -> Result<Result<exec::RawOutput, ExecError>, String>,
) -> Result<S, String> {
    for (index, args) in steps.iter().enumerate() {
        ctx.work(1)?;
        let done = i64::try_from(index).map_err(|_| "action count overflow")?;
        let out = match execute(args)? {
            Err(ExecError::Spawn(_)) => return Ok(failure(1, 0, done)),
            Err(ExecError::Io(_)) => return Ok(failure(2, 0, done)),
            Err(ExecError::InvalidUtf8(_)) => return Ok(failure(5, 0, done)),
            Err(ExecError::InvalidArguments) => return Ok(failure(0, 0, done)),
            Ok(out) => out,
        };
        ctx.check()?;
        match out.status {
            ExecStatus::Exited(0) => (),
            ExecStatus::Exited(code) => return Ok(failure(3, code, done)),
            ExecStatus::Signalled(signal) => return Ok(failure(4, signal.unwrap_or(0), done)),
        }
        if index + 1 == steps.len() {
            let _reservation = ctx.reserve(out.stdout.len() as u64)?;
            let Ok(stdout) = std::str::from_utf8(&out.stdout) else {
                return Ok(failure(5, 0, done));
            };
            let body = stdout
                .strip_suffix("\r\n")
                .or_else(|| stdout.strip_suffix('\n'))
                .unwrap_or(stdout);
            let valid = match args[1].as_str() {
                "create" => body.starts_with("https://") && !body.contains(char::is_whitespace),
                op => serde_json::from_str::<serde_json::Value>(body).is_ok_and(|v| {
                    if op == "list" {
                        v.is_array()
                    } else {
                        v.is_object()
                    }
                }),
            };
            if !valid {
                return Ok(failure(6, 0, done));
            }
            return Ok(S::Data {
                tag: hiko_builtin_meta::RESULT_OK_TAG,
                fields: vec![S::String(body.into())],
            });
        }
    }
    Err("missing final GitHub response".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(status: ExecStatus, body: &str) -> exec::RawOutput {
        exec::RawOutput {
            status,
            stdout: body.into(),
            stderr: "private authentication message".into(),
        }
    }
    #[test]
    fn ordered_action_work_counts_one_launch_per_step() {
        for n in [256, 512, 1024] {
            let mut heap = Heap::new();
            let steps = vec![vec!["issue".into(), "close".into()]; n];
            let held: Vec<_> = (0..n)
                .map(|_| argv_storage(&mut heap, &["a/b", ""]).unwrap())
                .collect();
            let ctx = JobContext::new(&heap, None);
            let mut calls = 0;
            let value = run(&ctx, &steps, |_| {
                calls += 1;
                Ok(Ok(output(
                    ExecStatus::Exited(if calls == n { 1 } else { 0 }),
                    "",
                )))
            })
            .unwrap();
            assert!(matches!(value, S::Data { tag: 1, .. }));
            assert_eq!(calls, n);
            assert_eq!(heap.host_work_used(), 516 * n as u64);
            println!(
                "argv+launch actions={n} calls={calls} host_work={}",
                heap.host_work_used()
            );
            drop(held);
        }
    }
    #[test]
    fn stop_at_second_action_without_stderr_inference() {
        let ctx = JobContext::new(&Heap::new(), None);
        let steps = ["close", "reopen", "edit", "view"].map(|s| vec!["issue".into(), s.into()]);
        let mut calls = Vec::new();
        let result = run(&ctx, &steps, |args| {
            calls.push(args[1].clone());
            Ok(Ok(output(
                ExecStatus::Exited(if calls.len() == 1 { 0 } else { 17 }),
                "",
            )))
        })
        .unwrap();
        assert_eq!(calls, ["close", "reopen"]);
        assert_eq!(format!("{result:?}"), format!("{:?}", failure(3, 17, 1)));
    }
    #[test]
    fn distinguish_failures_and_preserve_json_whitespace() {
        let ctx = JobContext::new(&Heap::new(), None);
        let steps = [view("a/b", 1)];
        use hiko_builtin_meta::ExecIoKind;
        let binary = |status| exec::RawOutput {
            status,
            stdout: vec![255],
            stderr: vec![255],
        };
        for (out, kind, detail) in [
            (Ok(binary(ExecStatus::Exited(0))), 5, 0),
            (Ok(binary(ExecStatus::Exited(17))), 3, 17),
            (Ok(binary(ExecStatus::Signalled(Some(9)))), 4, 9),
            (Err(ExecError::Spawn(ExecIoKind::NotFound)), 1, 0),
            (Err(ExecError::Io(ExecIoKind::Other)), 2, 0),
            (Ok(output(ExecStatus::Signalled(Some(9)), "")), 4, 9),
            (Ok(output(ExecStatus::Exited(0), "[]")), 6, 0),
        ] {
            let mut once = Some(out);
            let value = run(&ctx, &steps, |_| Ok(once.take().unwrap())).unwrap();
            assert_eq!(
                format!("{value:?}"),
                format!("{:?}", failure(kind, detail, 0))
            );
        }
        let value = run(&ctx, &steps, |_| {
            Ok(Ok(output(ExecStatus::Exited(0), "  {}  \n")))
        })
        .unwrap();
        assert!(
            matches!(&value,S::Data{tag:0,fields} if matches!(&fields[0],S::String(s) if &**s=="  {}  "))
        );
    }
    #[test]
    fn requires_lists_every_library_import() {
        assert_eq!(GITHUB.undeclared_imports(), Ok(vec![]));
    }
}
