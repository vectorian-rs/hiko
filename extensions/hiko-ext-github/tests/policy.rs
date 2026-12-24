//! The repository allowlist and the module, without `gh` or the network:
//! real calls are refused before launch; wrapper results use synthetic jobs.

use hiko_compile::chunk::CompiledProgram;
use hiko_compile::compiler::{Compiler, ModuleLoaderOptions};
use hiko_ext_github::GITHUB;
use hiko_vm::config::RunConfig;
use hiko_vm::extension::{AsyncJob, Extension};
use hiko_vm::sendable::{SendableValue as S, serialize};
use hiko_vm::value::Value;

const LINKED: &[&Extension] = &[&GITHUB];
const TRUSTED: hiko_vm::extension::NativeHost = hiko_vm::extension::NativeHost::Trusted {
    max_live_calls: 8,
    max_calls: 100,
};

fn compile(source: &str, config: &RunConfig) -> CompiledProgram {
    let tokens = hiko_syntax::lexer::Lexer::new(source, 0)
        .tokenize()
        .expect("lex");
    let program = hiko_syntax::parser::Parser::new(tokens)
        .parse_program()
        .expect("parse");
    let configured = config.configured_extensions(LINKED).expect("linked");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let cache = std::env::temp_dir().join(format!(
        "hiko-github-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir(&cache).unwrap();
    let options = ModuleLoaderOptions {
        local_package_root: Some(root.join("libraries")),
        cache_dir: Some(cache.clone()),
        extensions: Extension::compile_surface(&configured),
        ..Default::default()
    };
    let result = Compiler::compile_file_with_options(program, &root.join("script.hml"), options);
    std::fs::remove_dir_all(cache).unwrap();
    result.expect("compile").0
}

fn run_error(source: &str, policy: &str) -> String {
    let config = RunConfig::from_toml(policy).expect("config");
    let program = compile(source, &config);
    let mut vm = config
        .build_vm_with_extensions(program, LINKED, TRUSTED)
        .expect("build");
    vm.run().expect_err("the call must be refused").message
}

#[test]
fn a_repo_outside_the_allowlist_is_refused() {
    let err = run_error(
        r#"val _ = github_issue_create ("evil-org/nope", "title", "body")"#,
        "[extensions.github]\ncreate = [\"vectorian-rs/hiko\"]\n",
    );
    assert!(err.contains("repo is not in the allowed repos"), "{err}");
}

#[test]
fn an_operation_without_a_list_may_use_no_repo() {
    let err = run_error(
        r#"import Github.Issue
val _ = Issue.update "vectorian-rs/hiko" 1 [Issue.close]"#,
        "[extensions.github]\nview = [\"vectorian-rs/hiko\"]\n",
    );
    assert!(
        err.contains("github_issue_update: repo is not in the allowed repos"),
        "{err}"
    );
}

#[test]
fn invalid_last_action_never_launches_and_reports_zero_completion() {
    let config = RunConfig::from_toml("[extensions.github]\nupdate=['a/b']").unwrap();
    let program = compile(
        r#"import Github.Issue
import Std.Result
val _ : String -> Int -> List(Issue.Action) -> Result.Result(String, Issue.Error) = Issue.update
val result = Issue.update "a/b" 1 [Issue.close, Issue.reopen, Issue.set_title ""]
val ok = case result of
    Result.Err (Issue.Update {completed=n,cause=Issue.InvalidInput}) => n = 0
  | _ => false"#,
        &config,
    );
    let mut vm = config
        .build_vm_with_extensions(program, LINKED, TRUSTED)
        .unwrap();
    vm.run().unwrap();
    assert!(matches!(
        vm.get_global("ok"),
        Some(hiko_vm::value::Value::Bool(true))
    ));
}

fn success(text: &str) -> AsyncJob {
    let value = S::String(text.into());
    Box::new(move |_| {
        Ok(S::Data {
            tag: hiko_builtin_meta::RESULT_OK_TAG,
            fields: vec![value],
        })
    })
}

fn failure(kind: i64, detail: i64, completed: i64) -> AsyncJob {
    Box::new(move |_| {
        Ok(S::Data {
            tag: hiko_builtin_meta::RESULT_ERR_TAG,
            fields: vec![S::Tuple(vec![
                S::Int(kind),
                S::Int(detail),
                S::Int(completed),
            ])],
        })
    })
}

const ACTIONS: &str = r#"val actions = [Issue.add_label "add", Issue.set_title "new title", Issue.close,
               Issue.remove_label "remove", Issue.reopen, Issue.set_body "new body"]"#;

fn update(args: &[Value], heap: &mut hiko_vm::heap::Heap) -> Result<AsyncJob, String> {
    let S::Tuple(fields) = &serialize(args[0], heap)? else {
        panic!("update tuple")
    };
    let [S::String(repo), S::Int(37), S::List(actions)] = fields.as_slice() else {
        panic!("update arguments")
    };
    let expected = [
        (2, "add"),
        (0, "new title"),
        (4, ""),
        (3, "remove"),
        (5, ""),
        (1, "new body"),
    ];
    assert_eq!(actions.len(), expected.len());
    for (action, expected) in actions.iter().zip(expected) {
        let S::Tuple(pair) = action else {
            panic!("action tuple")
        };
        let [S::Int(tag), S::String(payload)] = pair.as_slice() else {
            panic!("action pair")
        };
        assert_eq!((*tag, payload.as_ref()), expected);
    }
    Ok(match repo.as_ref() {
        "test/update" => success("updated text"),
        "test/partial" => failure(3, 17, 2),
        "test/response" => failure(6, 0, 0),
        "test/negative" => failure(3, 17, -1),
        "test/unknown" => failure(99, 0, 0),
        _ => panic!("unexpected update: {repo}"),
    })
}

#[test]
fn malformed_update_failures_stop_the_vm() {
    let config = RunConfig::from_toml("[extensions.github]").unwrap();
    for repo in ["test/negative", "test/unknown"] {
        let source = format!(
            r#"import Github.Issue
{ACTIONS}
val _ = Issue.update "{repo}" 37 actions"#
        );
        let program = compile(&source, &config);
        let mut vm = config
            .build_vm_with_extensions(program, LINKED, TRUSTED)
            .unwrap();
        vm.register_async_builtin("github_issue_update", update)
            .unwrap();
        let err = vm.run().expect_err(repo);
        assert!(
            err.message.contains("invalid provider failure"),
            "{repo}: {err:?}"
        );
    }
}

#[test]
fn issue_preserves_arguments_results_and_causes() {
    let config = RunConfig::from_toml("[extensions.github]").unwrap();
    let source = [
        r#"import Github.Issue
import Std.Result
import Std.Option"#,
        ACTIONS,
        r#"
val created = case Issue.create "test/create" "title" "body" of
    Result.Ok s => s = "created-url" | _ => false
val viewed = case Issue.view "test/view" 23 of
    Result.Ok s => s = "view text" | _ => false
val empty = case Issue.list_open "test/empty" of
    Result.Ok s => s = "[]" | _ => false
val listed = case Issue.list_open "test/list" of
    Result.Ok s => s = "[ {\"number\": 42} ]" | _ => false
val updated = case Issue.update "test/update" 37 actions of
    Result.Ok s => s = "updated text" | _ => false
val invalid = case Issue.create "test/invalid" "title" "body" of
    Result.Err (Issue.Create Issue.InvalidInput) => true | _ => false
val spawn = case Issue.view "test/spawn" 23 of
    Result.Err (Issue.View Issue.Spawn) => true | _ => false
val io = case Issue.list_open "test/io" of
    Result.Err (Issue.ListOpen Issue.Io) => true | _ => false
val partial = case Issue.update "test/partial" 37 actions of
    Result.Err (Issue.Update {completed=n,cause=Issue.Exited 17}) => n = 2 | _ => false
val no_signal = case Issue.view "test/none" 23 of
    Result.Err (Issue.View (Issue.Signalled Option.None)) => true | _ => false
val signal = case Issue.view "test/some" 23 of
    Result.Err (Issue.View (Issue.Signalled (Option.Some 9))) => true | _ => false
val utf8 = case Issue.list_open "test/utf8" of
    Result.Err (Issue.ListOpen Issue.InvalidUtf8) => true | _ => false
val response = case Issue.update "test/response" 37 actions of
    Result.Err (Issue.Update {completed=n,cause=Issue.InvalidResponse}) => n = 0 | _ => false"#,
    ]
    .join("\n");
    let program = compile(&source, &config);
    let mut vm = config
        .build_vm_with_extensions(program, LINKED, TRUSTED)
        .unwrap();
    vm.register_async_builtin("github_issue_create", |args, heap| {
        let S::Tuple(fields) = &serialize(args[0], heap)? else {
            panic!("create tuple")
        };
        let [S::String(repo), S::String(title), S::String(body)] = fields.as_slice() else {
            panic!("create arguments")
        };
        assert_eq!((title.as_ref(), body.as_ref()), ("title", "body"));
        Ok(match repo.as_ref() {
            "test/create" => success("created-url"),
            "test/invalid" => failure(0, 0, 0),
            _ => panic!("unexpected create: {repo}"),
        })
    })
    .unwrap();
    vm.register_async_builtin("github_issue_view", |args, heap| {
        let S::Tuple(fields) = &serialize(args[0], heap)? else {
            panic!("view tuple")
        };
        let [S::String(repo), S::Int(23)] = fields.as_slice() else {
            panic!("view arguments")
        };
        Ok(match repo.as_ref() {
            "test/view" => success("view text"),
            "test/spawn" => failure(1, 0, 0),
            "test/none" => failure(4, 0, 0),
            "test/some" => failure(4, 9, 0),
            _ => panic!("unexpected view: {repo}"),
        })
    })
    .unwrap();
    vm.register_async_builtin("github_issue_list", |args, heap| {
        let S::String(repo) = &serialize(args[0], heap)? else {
            panic!("list repo")
        };
        Ok(match repo.as_ref() {
            "test/empty" => success("[]"),
            "test/list" => success(r#"[ {"number": 42} ]"#),
            "test/io" => failure(2, 0, 0),
            "test/utf8" => failure(5, 0, 0),
            _ => panic!("unexpected list: {repo}"),
        })
    })
    .unwrap();
    vm.register_async_builtin("github_issue_update", update)
        .unwrap();
    vm.run().unwrap();
    for name in [
        "created",
        "viewed",
        "empty",
        "listed",
        "updated",
        "invalid",
        "spawn",
        "io",
        "partial",
        "no_signal",
        "signal",
        "utf8",
        "response",
    ] {
        assert!(
            matches!(vm.get_global(name), Some(Value::Bool(true))),
            "{name}"
        );
    }
}

#[test]
fn issue_create_outside_the_allowlist_is_terminal() {
    let err = run_error(
        r#"import Github.Issue
val _ = Issue.create "test/denied" "title" "body""#,
        "[extensions.github]\ncreate=['test/allowed']",
    );
    assert!(
        err.contains("github_issue_create: repo is not in the allowed repos"),
        "{err}"
    );
}

#[test]
fn unknown_policy_keys_are_rejected() {
    let config = RunConfig::from_toml("[extensions.github]\ndelete = [\"a/b\"]\n").expect("config");
    let program = compile("val x = 1", &config);
    let err = config
        .build_vm_with_extensions(program, LINKED, TRUSTED)
        .err()
        .expect("unknown key must fail");
    assert!(
        err.contains("extensions.github: unknown field `delete`"),
        "{err}"
    );
}
