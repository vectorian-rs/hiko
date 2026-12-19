//! The repository allowlist and the module, without `gh` or the network:
//! every call here is refused before `gh` would run.

use hiko_compile::chunk::CompiledProgram;
use hiko_compile::compiler::{Compiler, ModuleLoaderOptions};
use hiko_ext_github::GITHUB;
use hiko_vm::config::RunConfig;
use hiko_vm::extension::Extension;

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
    let options = ModuleLoaderOptions {
        local_package_root: Some(root.join("libraries")),
        cache_dir: Some(std::env::temp_dir().join("hiko-github-test-cache")),
        extensions: Extension::compile_surface(&configured),
        ..Default::default()
    };
    Compiler::compile_file_with_options(program, &root.join("script.hml"), options)
        .expect("compile")
        .0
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
