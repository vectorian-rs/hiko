//! The policy and the host-resource accounting, without AWS credentials or
//! the network: all listings use mocked providers.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use hiko_compile::chunk::CompiledProgram;
use hiko_compile::compiler::{
    Compiler, EmbeddedModule, EmbeddedSources, ModuleLoaderOptions, module_cache_path,
};
use hiko_ext_aws::AWS;
use hiko_vm::config::RunConfig;
use hiko_vm::extension::Extension;

const LINKED: &[&Extension] = &[&AWS];
const TRUSTED: hiko_vm::extension::NativeHost = hiko_vm::extension::NativeHost::Trusted {
    max_live_calls: 8,
    max_calls: 100,
};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn parse(source: &str) -> hiko_syntax::ast::Program {
    let tokens = hiko_syntax::lexer::Lexer::new(source, 0)
        .tokenize()
        .expect("lex");
    hiko_syntax::parser::Parser::new(tokens)
        .parse_program()
        .expect("parse")
}

/// A new project directory whose lockfile pins `modules` of the
/// repository's Std package, with the hashes its `package.toml` lists. The
/// tests do not depend on the repository's own lockfile.
fn project(name: &str, modules: &[&str]) -> PathBuf {
    let package: toml::Table = toml::from_str(
        &std::fs::read_to_string(repo().join("libraries/Std-v0.1.0/package.toml")).unwrap(),
    )
    .unwrap();
    let dir = temp_dir(name);
    std::fs::write(
        dir.join("hiko.toml"),
        "[defaults]\nlockfile = \"hiko.lock.toml\"\n\n[registries.local]\nurl = \"http://127.0.0.1:8000\"\n\n[dependencies]\nStd = { version = \"0.1.0\", registry = \"local\" }\n",
    )
    .unwrap();
    let mut lock = "schema_version = 1\n\n[packages.Std]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = \"http://127.0.0.1:8000/Std-v0.1.0\"\n\n[packages.Std.modules]\n".to_string();
    for module in modules {
        let hash = package["modules"][*module].as_str().unwrap();
        lock.push_str(&format!("{module} = \"{hash}\"\n"));
    }
    std::fs::write(dir.join("hiko.lock.toml"), lock).unwrap();
    dir
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hiko-ext-aws-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::canonicalize(dir).unwrap()
}

/// The project most tests compile in: it pins Std.Result, which the AWS
/// modules import.
fn with_result() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| project("with-result", &["Result", "Option"]))
}

/// The extension surface `config` turns on, and the repository's packages
/// without the module server or the user's cache.
fn loader_options(config: &RunConfig) -> ModuleLoaderOptions {
    let configured = config.configured_extensions(LINKED).expect("linked");
    ModuleLoaderOptions {
        extensions: Extension::compile_surface(&configured),
        local_package_root: Some(repo().join("libraries")),
        // One directory for every run, so runs do not leave new ones.
        cache_dir: Some(std::env::temp_dir().join("hiko-ext-aws-test-cache")),
        ..Default::default()
    }
}

/// Compiles `source` as a script in `dir`, so its imports resolve through
/// the project `dir` belongs to, if any.
fn compile_in(
    dir: &Path,
    source: &str,
    options: ModuleLoaderOptions,
) -> Result<CompiledProgram, String> {
    Compiler::compile_file_with_options(parse(source), &dir.join("script.hml"), options)
        .map(|(program, _)| program)
        .map_err(|e| format!("{e:?}"))
}

fn run(source: &str, policy: &str) -> Result<(), String> {
    let config = RunConfig::from_toml(policy).expect("config");
    let program = compile_in(with_result(), source, loader_options(&config)).expect("compile");
    let mut vm = config
        .build_vm_with_extensions(program, LINKED, TRUSTED)
        .expect("build");
    vm.run().map_err(|e| e.message)
}

/// The end of an error whose fix is to declare and install Std.
const DECLARE_STD: &str = "if hiko.toml does not declare Std, add it with its version and registry (see docs/language/imports.md), then run 'hiko install'";

/// How `compile_in` reports a loader error with this exact message.
fn codegen(message: &str) -> String {
    format!("Codegen({message:?})")
}

fn outside_a_project(script: &str) -> String {
    format!(
        "module Aws.S3 of extension 'aws' needs Std.Result, which comes from a project's lockfile, but {script} has no hiko.toml in or above its directory; create one that declares Std with its version and registry (see docs/language/imports.md), then run 'hiko install'"
    )
}

const S3_POLICY: &str = "[extensions.aws]\nsso_profiles = [\"dev\"]\ns3 = true\n";

fn s3_options() -> ModuleLoaderOptions {
    loader_options(&RunConfig::from_toml(S3_POLICY).unwrap())
}

#[test]
fn aws_listings_are_std_results() {
    // The point of returning Std.Result: its functions apply directly.
    compile_in(
        with_result(),
        "import Aws.Config\nimport Aws.S3\nimport Std.Result\n\
         fun count c = Result.either (fn buckets => 1) (fn message => 0) (S3.list_buckets c)\n\
         val r : Result.Result(List(S3.Bucket), S3.Error) = S3.list_buckets (S3.client (Config.sso_profile \"dev\"))",
        s3_options(),
    )
    .expect("an S3 listing is a Std.Result");
}

#[test]
fn a_lockfile_without_std_result_is_an_error_naming_the_module() {
    let dir = project("without-result", &["List"]);
    let err = compile_in(&dir, "import Aws.S3", s3_options()).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result, which {} does not pin; {DECLARE_STD}",
            dir.join("hiko.lock.toml").display()
        ))
    );
    // Aws.Config imports nothing, so it needs nothing.
    compile_in(&dir, "import Aws.Config", s3_options()).expect("Aws.Config alone");
}

#[test]
fn the_error_names_the_lockfile_the_project_uses() {
    let dir = project("renamed-lockfile", &["List"]);
    let manifest = std::fs::read_to_string(dir.join("hiko.toml")).unwrap();
    std::fs::write(
        dir.join("hiko.toml"),
        manifest.replace("hiko.lock.toml", "release.lock.toml"),
    )
    .unwrap();
    std::fs::rename(dir.join("hiko.lock.toml"), dir.join("release.lock.toml")).unwrap();
    let err = compile_in(&dir, "import Aws.S3", s3_options()).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result, which {} does not pin; {DECLARE_STD}",
            dir.join("release.lock.toml").display()
        ))
    );
}

#[test]
fn outside_a_project_the_error_names_the_extension() {
    let dir = temp_dir("no-project");
    let err = compile_in(&dir, "import Aws.S3", s3_options()).unwrap_err();
    assert_eq!(
        err,
        codegen(&outside_a_project(
            &dir.join("script.hml").display().to_string()
        ))
    );
}

#[test]
fn with_no_entry_file_the_error_says_this_program() {
    let err = Compiler::compile_with_options(parse("import Aws.S3"), s3_options())
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
        .unwrap_err();
    assert_eq!(err, codegen(&outside_a_project("this program")));
}

#[test]
fn outside_a_project_aws_config_compiles() {
    let dir = temp_dir("config-no-project");
    compile_in(&dir, "import Aws.Config", s3_options()).expect("Aws.Config imports nothing");
}

#[test]
fn a_project_with_no_lockfile_ends_in_the_fix() {
    let dir = project("no-lockfile", &["Result"]);
    std::fs::remove_file(dir.join("hiko.lock.toml")).unwrap();
    let err = compile_in(&dir, "import Aws.S3", s3_options()).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result: project manifest '{}' references missing module lockfile '{}'; {DECLARE_STD}",
            dir.join("hiko.toml").display(),
            dir.join("hiko.lock.toml").display()
        ))
    );
}

#[test]
fn a_lockfile_that_lacks_a_declared_std_ends_in_the_fix() {
    let dir = project("lacks-std", &["Result"]);
    std::fs::write(dir.join("hiko.lock.toml"), "schema_version = 1\n").unwrap();
    let err = compile_in(&dir, "import Aws.S3", s3_options()).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result: dependency 'Std' declared in project manifest '{}' is missing from module lockfile '{}'; {DECLARE_STD}",
            dir.join("hiko.toml").display(),
            dir.join("hiko.lock.toml").display()
        ))
    );
}

#[test]
fn a_lockfile_pinning_an_undeclared_std_ends_in_the_fix() {
    let dir = project("undeclared-std", &["Result"]);
    let manifest = std::fs::read_to_string(dir.join("hiko.toml")).unwrap();
    std::fs::write(dir.join("hiko.toml"), manifest.replace("Std =", "Other =")).unwrap();
    let err = compile_in(&dir, "import Aws.S3", s3_options()).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result: package 'Std' in '{}' is not declared in project manifest '{}'; {DECLARE_STD}",
            dir.join("hiko.lock.toml").display(),
            dir.join("hiko.toml").display()
        ))
    );
}

#[test]
fn a_loader_error_about_another_package_keeps_its_own_message() {
    let dir = project("other-package", &["Result"]);
    let lock = std::fs::read_to_string(dir.join("hiko.lock.toml")).unwrap();
    std::fs::write(
        dir.join("hiko.lock.toml"),
        format!("{lock}\n[packages.Other]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = \"http://127.0.0.1:8000/Other-v0.1.0\"\n\n[packages.Other.modules]\n"),
    )
    .unwrap();
    let err = compile_in(&dir, "import Aws.S3", s3_options()).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result: package 'Other' in '{}' is not declared in project manifest '{}'",
            dir.join("hiko.lock.toml").display(),
            dir.join("hiko.toml").display()
        ))
    );
}

/// An extension module whose one requirement has an import of its own.
static LOGGING: Extension = Extension {
    name: "logging",
    types: &[],
    builtins: &[],
    modules: &[(
        "Logging.M",
        "import Std.Log\nstructure M = struct\n  val n = 1\nend\n",
    )],
    requires: &["Std.Log"],
    configure: |_| Ok(std::sync::Arc::new(())),
};

fn logging_options() -> ModuleLoaderOptions {
    ModuleLoaderOptions {
        extensions: Extension::compile_surface(&[&LOGGING]),
        ..s3_options()
    }
}

#[test]
fn a_librarys_own_imports_are_not_checked_against_requires() {
    assert_eq!(LOGGING.undeclared_imports(), Ok(vec![]));
    let dir = project(
        "logging",
        &["Log", "Option", "Env", "Result", "Time", "Natural", "Stdio"],
    );
    compile_in(&dir, "import Logging.M", logging_options()).expect("Std.Log imports Std.Option");
}

#[test]
fn a_librarys_own_unpinned_import_names_the_lockfile_and_the_fix() {
    let dir = project("logging-unpinned", &["Log"]);
    let err = compile_in(&dir, "import Logging.M", logging_options()).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module 'Option' in package 'Std' for named import 'Std.Option' not found in {}; {DECLARE_STD}",
            dir.join("hiko.lock.toml").display()
        ))
    );
}

/// `s3_options` with `extension` as the only extension.
fn nested_options(extension: &'static Extension) -> ModuleLoaderOptions {
    ModuleLoaderOptions {
        extensions: Extension::compile_surface(&[extension]),
        ..s3_options()
    }
}

#[test]
fn an_import_in_a_let_is_checked_when_the_script_loaded_it_first() {
    // Imports are top-level only since #186; the undeclared import is still
    // checked even when the script already loaded the same module.
    static NESTED: Extension = Extension {
        name: "nested",
        types: &[],
        builtins: &[],
        modules: &[("Nested.M", "import Std.Result\nval n = 1\n")],
        requires: &[],
        configure: |_| Ok(std::sync::Arc::new(())),
    };
    let err = compile_in(
        with_result(),
        "import Std.Result\nimport Nested.M",
        nested_options(&NESTED),
    )
    .unwrap_err();
    assert_eq!(
        err,
        codegen(
            "module Nested.M of extension 'nested' imports Std.Result, which the extension does not list in its requires; add it to requires in the extension's Extension"
        )
    );
}

#[test]
fn a_use_in_a_let_is_refused_when_the_script_used_the_file_first() {
    static NESTED: Extension = Extension {
        name: "nested",
        types: &[],
        builtins: &[],
        modules: &[("Nested.M", "val n = let use \"./helper.hml\" in 1 end\n")],
        requires: &[],
        configure: |_| Ok(std::sync::Arc::new(())),
    };
    let dir = temp_dir("nested-use");
    std::fs::write(dir.join("helper.hml"), "val helper = 1\n").unwrap();
    let err = compile_in(&dir, "import Nested.M", nested_options(&NESTED)).unwrap_err();
    assert_eq!(
        err,
        codegen(
            "parse error in 'Nested.M': use was removed; use import Proj.<Module> for local modules under src/"
        )
    );
}

static PATHS: Extension = Extension {
    name: "paths",
    types: &[],
    builtins: &[],
    modules: &[("Paths.M", "import __Builtin.Path\nval n = 1\n")],
    requires: &["__Builtin.Path"],
    configure: |_| Ok(std::sync::Arc::new(())),
};

#[test]
fn requires_cannot_grant_internal_builtins_without_a_project() {
    let dir = temp_dir("builtin-no-project");
    assert!(
        compile_in(&dir, "import Paths.M", nested_options(&PATHS))
            .unwrap_err()
            .contains("requires cannot list internal module '__Builtin.Path'")
    );
}

#[test]
fn requires_cannot_grant_internal_builtins_in_embedded_programs() {
    static NOTHING: EmbeddedSources = EmbeddedSources { modules: &[] };
    let options = ModuleLoaderOptions {
        embedded: Some(&NOTHING),
        ..nested_options(&PATHS)
    };
    assert!(
        compile_in(with_result(), "import Paths.M", options)
            .unwrap_err()
            .contains("requires cannot list internal module '__Builtin.Path'")
    );
}

/// The end of an error that `hiko install` repairs.
const REWRITE_LOCKFILE: &str =
    "run 'hiko install', which fetches the modules and rewrites the lockfile from hiko.toml";

/// `project`, with `from` in its manifest replaced by `to`.
fn project_with_manifest(name: &str, from: &str, to: &str) -> PathBuf {
    let dir = project(name, &["Result"]);
    let manifest = std::fs::read_to_string(dir.join("hiko.toml")).unwrap();
    assert!(manifest.contains(from));
    std::fs::write(dir.join("hiko.toml"), manifest.replace(from, to)).unwrap();
    dir
}

#[test]
fn a_version_mismatch_ends_in_the_fix() {
    let dir = project_with_manifest("version", "version = \"0.1.0\"", "version = \"0.2.0\"");
    let err = compile_in(&dir, "import Aws.S3", s3_options()).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result: dependency 'Std' version mismatch: project manifest '{}' requires 0.2.0, but module lockfile '{}' resolves 0.1.0; {REWRITE_LOCKFILE}",
            dir.join("hiko.toml").display(),
            dir.join("hiko.lock.toml").display()
        ))
    );
}

#[test]
fn a_source_mismatch_ends_in_the_fix() {
    let dir = project_with_manifest("source", "127.0.0.1:8000", "127.0.0.1:9000");
    let err = compile_in(&dir, "import Aws.S3", s3_options()).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result: dependency 'Std' source mismatch: project manifest '{}' expects 'http://127.0.0.1:9000/Std-v0.1.0', but module lockfile '{}' resolves 'http://127.0.0.1:8000/Std-v0.1.0'; {REWRITE_LOCKFILE}",
            dir.join("hiko.toml").display(),
            dir.join("hiko.lock.toml").display()
        ))
    );
}

#[test]
fn an_unknown_registry_ends_in_the_fix() {
    let dir = project_with_manifest("registry", "registry = \"local\"", "registry = \"gone\"");
    let err = compile_in(&dir, "import Aws.S3", s3_options()).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result: dependency 'Std' references unknown registry 'gone' in project manifest '{}'; add [registries.gone] to hiko.toml (see docs/language/imports.md), then run 'hiko install'",
            dir.join("hiko.toml").display()
        ))
    );
}

/// The hash `libraries/Std-v0.1.0/package.toml` lists for `Std.Result`.
fn std_result_hash() -> String {
    let package: toml::Table = toml::from_str(
        &std::fs::read_to_string(repo().join("libraries/Std-v0.1.0/package.toml")).unwrap(),
    )
    .unwrap();
    let hash = package["modules"]["Result"].as_str().unwrap();
    hash.strip_prefix("blake3:").unwrap().to_string()
}

#[test]
fn a_wrong_pinned_hash_says_to_check_before_repinning() {
    let dir = project("wrong-hash", &["Result"]);
    let wrong = "0".repeat(64);
    let lock = std::fs::read_to_string(dir.join("hiko.lock.toml")).unwrap();
    std::fs::write(
        dir.join("hiko.lock.toml"),
        lock.replace(&std_result_hash(), &wrong),
    )
    .unwrap();
    let err = compile_in(&dir, "import Aws.S3", s3_options()).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result: local named import 'Std.Result' ({}) failed BLAKE3 verification: expected {wrong}, got {}; the source differs from the lockfile's pin, so find out why at the registry before 'hiko install' replaces the pin",
            repo()
                .join("libraries/Std-v0.1.0/modules/Result.hml")
                .display(),
            std_result_hash()
        ))
    );
}

/// `project`, with Std at the registry on `authority`.
fn project_at(name: &str, authority: &str) -> PathBuf {
    let dir = project_with_manifest(name, "127.0.0.1:8000", authority);
    let lock = std::fs::read_to_string(dir.join("hiko.lock.toml")).unwrap();
    std::fs::write(
        dir.join("hiko.lock.toml"),
        lock.replace("127.0.0.1:8000", authority),
    )
    .unwrap();
    dir
}

#[test]
fn a_corrupt_cache_names_the_extension_and_explicit_repair() {
    let dir = project("corrupt-cache", &["Result"]);
    let cache = dir.join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    let cached = module_cache_path(
        &cache,
        "http://127.0.0.1:8000/Std-v0.1.0/modules/Result.hml",
        &std_result_hash(),
    );
    std::fs::write(&cached, "tampered").unwrap();
    let options = ModuleLoaderOptions {
        local_package_root: None,
        cache_dir: Some(cache),
        ..s3_options()
    };
    let err = compile_in(&dir, "import Aws.S3", options).unwrap_err();
    for detail in [
        "module Aws.S3 of extension 'aws' needs Std.Result",
        "cached named import 'Std.Result'",
        cached.to_str().unwrap(),
        "failed BLAKE3 verification",
        &format!("expected {}", std_result_hash()),
        "run 'hiko install' to populate or repair the module cache",
    ] {
        assert!(err.contains(detail), "missing {detail:?}: {err}");
    }
    assert_eq!(std::fs::read_to_string(cached).unwrap(), "tampered");
}

#[test]
fn a_cached_module_that_cannot_be_read_says_to_repair_it() {
    let dir = project("unreadable-cache", &["Result"]);
    let cache = dir.join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    let cached = module_cache_path(
        &cache,
        "http://127.0.0.1:8000/Std-v0.1.0/modules/Result.hml",
        &std_result_hash(),
    );
    std::fs::write(&cached, [0xff]).unwrap();
    let options = ModuleLoaderOptions {
        local_package_root: None,
        cache_dir: Some(cache),
        ..s3_options()
    };
    let err = compile_in(&dir, "import Aws.S3", options).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result: cannot read cached module '{}': stream did not contain valid UTF-8; repair or remove that file",
            cached.display()
        ))
    );
}

#[test]
fn a_local_module_that_cannot_be_read_says_to_repair_it() {
    let dir = project("unreadable-local", &["Result"]);
    let modules = dir.join("libraries/Std-v0.1.0/modules");
    std::fs::create_dir_all(&modules).unwrap();
    std::fs::write(modules.join("Result.hml"), [0xff]).unwrap();
    let options = ModuleLoaderOptions {
        local_package_root: Some(dir.join("libraries")),
        ..s3_options()
    };
    let err = compile_in(&dir, "import Aws.S3", options).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result: cannot read local module '{}': stream did not contain valid UTF-8; repair or remove that file",
            modules.join("Result.hml").display()
        ))
    );
}

#[test]
fn a_missing_cache_names_the_extension_and_explicit_install() {
    let dir = project_at("missing-cache", "127.0.0.1:1");
    let cache = dir.join("cache");
    let cached = module_cache_path(
        &cache,
        "http://127.0.0.1:1/Std-v0.1.0/modules/Result.hml",
        &std_result_hash(),
    );
    let options = ModuleLoaderOptions {
        local_package_root: None,
        cache_dir: Some(cache.clone()),
        ..s3_options()
    };
    let err = compile_in(&dir, "import Aws.S3", options).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result: named import 'Std.Result' is missing from module cache '{}'; run 'hiko install' to populate or repair the module cache",
            cached.display()
        ))
    );
    assert!(!cache.exists(), "compilation must not create the cache");
}

#[test]
fn an_embedded_module_failing_its_hash_names_the_extension_and_the_fix() {
    static WRONG: EmbeddedSources = EmbeddedSources {
        modules: &[EmbeddedModule {
            import_name: "Std.Result",
            version: "0.1.0",
            base_url: "http://127.0.0.1:8000/Std-v0.1.0",
            dependencies: &[],
            blake3: "blake3:0000000000000000000000000000000000000000000000000000000000000000",
            source: include_str!("../../../libraries/Std-v0.1.0/modules/Result.hml"),
        }],
    };
    let options = ModuleLoaderOptions {
        embedded: Some(&WRONG),
        ..s3_options()
    };
    let err = compile_in(with_result(), "import Aws.S3", options).unwrap_err();
    assert_eq!(
        err,
        codegen(&format!(
            "module Aws.S3 of extension 'aws' needs Std.Result: embedded module 'Std.Result' failed BLAKE3 verification: expected {}, got {}; the artifact's source differs from its pin, so rebuild it with build-vm --lock",
            "0".repeat(64),
            std_result_hash()
        ))
    );
}

#[test]
fn a_sealed_artifact_without_std_result_is_an_error_naming_the_extension() {
    // What `build-vm --ext aws` without `--lock` embeds: no modules.
    static NOTHING: EmbeddedSources = EmbeddedSources { modules: &[] };
    let options = ModuleLoaderOptions {
        embedded: Some(&NOTHING),
        ..s3_options()
    };
    let err = compile_in(with_result(), "import Aws.S3", options).unwrap_err();
    assert_eq!(
        err,
        codegen(
            "module Aws.S3 of extension 'aws' needs Std.Result, which this artifact does not embed; build it with --lock and a lockfile that pins Std.Result"
        )
    );
}

#[test]
fn an_sso_profile_outside_the_policy_is_refused() {
    let err = run(
        "import Aws.Config\nval c = Config.sso_profile \"prod\"",
        "[extensions.aws]\nsso_profiles = [\"dev\"]\n",
    )
    .unwrap_err();
    assert!(err.contains("profile is not in sso_profiles"), "{err}");
}

#[test]
fn there_is_no_instance_profile() {
    // Credentials come only from SSO profiles; the old key is refused.
    let table: toml::Value = toml::from_str("instance_profile = true").unwrap();
    let err = (AWS.configure)(&table).map(|_| ()).unwrap_err();
    assert!(err.contains("instance_profile"), "{err}");
}

#[test]
fn a_disabled_service_cannot_make_clients() {
    for (service, enabled) in [("SQS", "s3"), ("S3", "sqs")] {
        let err = run(
            &format!(
                r#"import Aws.Config
import Aws.{service}
val client = {service}.client (Config.sso_profile "dev")"#
            ),
            &format!("[extensions.aws]\nsso_profiles = ['dev']\n{enabled} = true\n"),
        )
        .unwrap_err();
        let key = service.to_lowercase();
        assert!(
            err.contains(&format!("aws_{key}_client: the service is not enabled")),
            "{err}"
        );
    }
}

#[test]
fn allowed_configs_and_clients_are_created_without_io() {
    run(
        "import Aws.Config\nimport Aws.S3\nval s3 = S3.client (Config.sso_profile \"dev\")",
        "[extensions.aws]\nsso_profiles = [\"dev\"]\ns3 = true\n",
    )
    .expect("no I/O happens before a listing");
}

#[test]
fn configs_count_against_their_host_resource_limit() {
    let err = run(
        "import Aws.Config\nval a = Config.sso_profile \"dev\"\nval b = Config.sso_profile \"dev\"",
        "[limits.host_resources]\naws_config = 1\n[extensions.aws]\nsso_profiles = [\"dev\"]\n",
    )
    .unwrap_err();
    assert!(err.contains("aws_config"), "{err}");
}

#[test]
fn cloudwatch_is_off_by_default() {
    let err = run(
        "import Aws.Config\nimport Aws.CloudWatch\nval c = CloudWatch.client (Config.sso_profile \"dev\")",
        "[extensions.aws]\nsso_profiles = [\"dev\"]\n",
    )
    .unwrap_err();
    assert!(
        err.contains("aws_cloudwatch_client: the service is not enabled"),
        "{err}"
    );
}

#[test]
fn an_enabled_cloudwatch_client_is_created_without_io() {
    run(
        "import Aws.Config\nimport Aws.CloudWatch\nval c = CloudWatch.client (Config.sso_profile \"dev\")",
        "[extensions.aws]\nsso_profiles = [\"dev\"]\ncloudwatch = true\n",
    )
    .expect("no I/O happens before a listing");
}

mod listings {
    use super::*;
    use hiko_builtin_meta::{OPTION_NONE_TAG, OPTION_SOME_TAG, RESULT_ERR_TAG, RESULT_OK_TAG};
    use hiko_vm::extension::{AsyncBuiltinFn, AsyncJob};
    use hiko_vm::sendable::SendableValue as S;
    use hiko_vm::value::Value;

    const SQS: (&str, &str) = ("SQS", "list_queues");
    const S3: (&str, &str) = ("S3", "list_buckets");

    fn reply(value: S) -> Result<AsyncJob, String> {
        Ok(Box::new(move |_| Ok(value)))
    }

    fn optional(value: Option<&str>) -> S {
        S::Data {
            tag: if value.is_some() {
                OPTION_SOME_TAG
            } else {
                OPTION_NONE_TAG
            },
            fields: value.into_iter().map(|s| S::String(s.into())).collect(),
        }
    }

    fn success(rows: Vec<S>) -> S {
        S::Data {
            tag: RESULT_OK_TAG,
            fields: vec![S::List(rows)],
        }
    }

    fn failure(kind: i64, code: Option<&str>) -> S {
        S::Data {
            tag: RESULT_ERR_TAG,
            fields: vec![S::Tuple(vec![S::Int(kind), optional(code)])],
        }
    }

    fn check((service, operation): (&str, &str), mock: AsyncBuiltinFn, assertion: Option<&str>) {
        let key = service.to_lowercase();
        let config = RunConfig::from_toml(&format!(
            "[extensions.aws]\nsso_profiles=['dev']\n{key}=true"
        ))
        .unwrap();
        let source = format!(
            r#"import Aws.Config
import Aws.{service}
import Std.List
import Std.Option
import Std.Result
val client = {service}.client (Config.sso_profile "dev")
val rows = {service}.{operation} client
{}"#,
            assertion.unwrap_or_default()
        );
        let program = compile_in(&repo(), &source, loader_options(&config)).unwrap();
        let mut vm = config
            .build_vm_with_extensions(program, LINKED, TRUSTED)
            .unwrap();
        vm.register_async_builtin(format!("aws_{key}_{operation}"), mock)
            .unwrap();
        if let Some(expected) = assertion {
            vm.run().unwrap();
            assert!(
                matches!(vm.get_global("ok"), Some(Value::Bool(true))),
                "{service}: {expected}"
            );
        } else {
            let err = vm.run().unwrap_err().message;
            assert!(
                err.contains("has no constructor with tag 99"),
                "{service}: {err}"
            );
        }
    }

    #[test]
    fn empty_listings_are_successes() {
        for listing in [SQS, S3] {
            check(
                listing,
                |_, _| reply(success(vec![])),
                Some("val ok = case rows of Result.Ok [] => true | _ => false"),
            );
        }
    }

    #[test]
    fn queues_keep_order_and_support_search() {
        check(
            SQS,
            |_, _| {
                reply(success(vec![
                    S::String("q2".into()),
                    S::String("q1".into()),
                ]))
            },
            Some(
                r#"fun lookup url = Result.map (List.find (fn q => q = url)) rows
val ok = case (rows, lookup "q1", lookup "absent") of
    (Result.Ok ["q2", "q1"], Result.Ok (Option.Some "q1"), Result.Ok Option.None) => true
  | _ => false"#,
            ),
        );
    }

    #[test]
    fn buckets_keep_optional_metadata_and_support_search() {
        check(
            S3,
            |_, _| {
                reply(success(vec![
                    S::Tuple(vec![
                        S::String("a".into()),
                        optional(None),
                        optional(Some("")),
                    ]),
                    S::Tuple(vec![
                        S::String("b".into()),
                        optional(Some("date")),
                        optional(Some("arn")),
                    ]),
                ]))
            },
            Some(
                r#"fun lookup name = Result.map (List.find (fn (n, _, _) => n = name)) rows
val ok = case (rows, lookup "b", lookup "absent") of
    (Result.Ok [("a", Option.None, Option.Some ""), ("b", Option.Some "date", Option.Some "arn")],
     Result.Ok (Option.Some ("b", Option.Some "date", Option.Some "arn")), Result.Ok Option.None) => true
  | _ => false"#,
            ),
        );
    }

    #[test]
    fn search_skips_the_predicate_and_preserves_each_listing_error() {
        let cases: [(AsyncBuiltinFn, &str); 5] = [
            (|_, _| reply(failure(0, None)), "Configuration"),
            (|_, _| reply(failure(1, None)), "Transport"),
            (|_, _| reply(failure(2, None)), "Service Option.None"),
            (
                |_, _| reply(failure(2, Some("Denied"))),
                r#"Service (Option.Some "Denied")"#,
            ),
            (|_, _| reply(failure(3, None)), "InvalidResponse"),
        ];
        for listing in [SQS, S3] {
            let service = listing.0;
            for (mock, cause) in cases {
                check(
                    listing,
                    mock,
                    Some(&format!(
                        r#"(* Evaluating the predicate must trap, even without testing builtins. *)
val found = Result.map (List.find (fn _ => 1 / 0 = 0)) rows
val ok = case (rows, found) of
    (Result.Err ({service}.{cause}), Result.Err ({service}.{cause})) => true
  | _ => false"#
                    )),
                );
            }
        }
    }

    #[test]
    fn malformed_listings_are_refused_by_the_vm() {
        for listing in [SQS, S3] {
            check(
                listing,
                |_, _| {
                    reply(S::Data {
                        tag: 99,
                        fields: vec![S::List(vec![])],
                    })
                },
                None,
            );
        }
    }
}

#[test]
fn mocked_cloudwatch_composes_absence_and_preserves_service_failure() {
    use hiko_vm::sendable::SendableValue as S;
    use hiko_vm::value::Value;
    let config =
        RunConfig::from_toml("[extensions.aws]\nsso_profiles=['dev']\ncloudwatch=true").unwrap();
    let source = r#"import Aws.Config
import Aws.CloudWatch
import Sre.CloudWatchAlarms
import Sre.Health
import Std.List
import Std.Result
import Std.Option
val client = CloudWatch.client (Config.sso_profile "dev")
val alarms = CloudWatch.alarms client
fun lookup name = Result.map (List.find (fn a => CloudWatch.name a = name)) alarms
val missing = lookup "missing"
val found = lookup "db"
val checks = CloudWatchAlarms.checks client
val ok = case (missing, found, checks) of
    (Result.Ok Option.None, Result.Ok Option.None, Result.Ok []) => true
  | (Result.Ok Option.None, Result.Ok (Option.Some a), Result.Ok [(_, Health.Unknown, Option.None, detail)]) =>
      CloudWatch.state a = "NEW" andalso detail = "metric: "
  | (Result.Err (CloudWatch.Service (Option.Some "Denied")), Result.Err _,
     Result.Err (CloudWatchAlarms.DescribeAlarms (CloudWatch.Service (Option.Some "Denied")))) => true
  | _ => false"#;
    let mocks: [hiko_vm::extension::AsyncBuiltinFn; 4] = [
        |_, _| {
            Ok(Box::new(|_| {
                Ok(S::Data {
                    tag: 0,
                    fields: vec![S::List(vec![])],
                })
            }))
        },
        |_, _| {
            Ok(Box::new(|_| {
                Ok(S::Data {
                    tag: 0,
                    fields: vec![S::List(vec![S::Tuple(vec![
                        S::String("db".into()),
                        S::String("NEW".into()),
                        S::String("metric".into()),
                        S::Data {
                            tag: 0,
                            fields: vec![],
                        },
                        S::Data {
                            tag: 1,
                            fields: vec![S::String("".into())],
                        },
                    ])])],
                })
            }))
        },
        |_, _| {
            Ok(Box::new(|_| {
                Ok(S::Data {
                    tag: 1,
                    fields: vec![S::Tuple(vec![
                        S::Int(2),
                        S::Data {
                            tag: 1,
                            fields: vec![S::String("Denied".into())],
                        },
                    ])],
                })
            }))
        },
        |_, _| {
            Ok(Box::new(|_| {
                Ok(S::Data {
                    tag: 99,
                    fields: vec![],
                })
            }))
        },
    ];
    for (i, mock) in mocks.into_iter().enumerate() {
        let program = compile_in(&repo(), source, loader_options(&config)).unwrap();
        let mut vm = config
            .build_vm_with_extensions(program, LINKED, TRUSTED)
            .unwrap();
        vm.register_async_builtin("aws_cloudwatch_describe_alarms", mock)
            .unwrap();
        if i == 3 {
            assert!(vm.run().is_err());
        } else {
            vm.run().unwrap();
            assert!(
                matches!(vm.get_global("ok"), Some(Value::Bool(true))),
                "mock {i}"
            );
        }
    }
}

#[test]
fn the_sre_cloudwatch_example_type_checks() {
    let path = repo().join("examples/sre/cloudwatch_alarms.hml");
    let source = std::fs::read_to_string(&path).expect("example");
    let config = RunConfig::from_toml("[extensions.aws]\ncloudwatch = true\n").expect("config");
    // The example is part of the repository's project (it imports Sre), so
    // it resolves through the repository's lockfile.
    Compiler::compile_file_with_options(parse(&source), &path, loader_options(&config))
        .unwrap_or_else(|e| panic!("{e:?}"));
}
