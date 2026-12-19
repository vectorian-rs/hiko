//! The extension API, through a small test extension: a sync builtin that
//! reads configured state, a host resource, an async builtin, a module, and
//! child processes that inherit all of it.

#[path = "extension/admission.rs"]
mod admission;
mod common;

hiko_vm::export_provider!(DENIED_EXPORT, admission::DENIED, admission::validate, []);

#[test]
fn linked_builtins_cannot_be_constructors() {
    static BAD: Extension = Extension {
        builtins: &[ExtensionBuiltin {
            name: "Emit",
            ..TEST.builtins[0]
        }],
        ..TEST
    };
    assert!(config("").configured_extensions(&[&BAD]).is_err());
}

use common::Captured;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use hiko_builtin_meta::BuiltinTypeSignature;
use hiko_compile::chunk::CompiledProgram;
use hiko_compile::compiler::{CompileError, Compiler, ModuleLoaderOptions};
use hiko_vm::config::RunConfig;
use hiko_vm::extension::{AsyncJob, Extension, ExtensionBuiltin, ExtensionFn, ExtensionState};
use hiko_vm::heap::Heap;
use hiko_vm::sendable::SendableValue;
use hiko_vm::threaded::ThreadedRuntime;
use hiko_vm::value::{HeapObject, Value};

struct Greeting {
    prefix: String,
}

const COUNTER: &str = "test_counter";

fn configure(table: &toml::Value) -> Result<ExtensionState, String> {
    let prefix = table
        .get("prefix")
        .and_then(toml::Value::as_str)
        .ok_or("expected a string `prefix`")?;
    Ok(Arc::new(Greeting {
        prefix: prefix.to_string(),
    }))
}

fn string_arg(args: &[Value], heap: &Heap) -> Result<String, String> {
    match args[0] {
        Value::Heap(r) => match heap.get(r).map_err(|e| e.to_string())? {
            HeapObject::String(s) => Ok(s.to_string()),
            _ => Err("expected a string".into()),
        },
        _ => Err("expected a string".into()),
    }
}

fn greet(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let name = string_arg(args, heap)?;
    let state = heap
        .extension_state::<Greeting>("test")
        .ok_or("test extension is not configured")?;
    let text = format!("{}{name}", state.prefix);
    heap.alloc(HeapObject::String(text.into()))
        .map(Value::Heap)
        .map_err(|e| e.to_string())
}

fn counter_new(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let start = match args[0] {
        Value::Int(n) => n,
        _ => return Err("expected an int".into()),
    };
    heap.alloc_extension_resource(COUNTER, Arc::new(AtomicI64::new(start)))
}

fn counter_next(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let counter = heap.extension_resource::<AtomicI64>(args[0], COUNTER, "counter_next")?;
    Ok(Value::Int(counter.fetch_add(1, Ordering::SeqCst)))
}

/// Uppercases its argument on the I/O pool.
fn shout(args: &[Value], heap: &mut Heap) -> Result<AsyncJob, String> {
    let text = string_arg(args, heap)?;
    Ok(Box::new(move |_| {
        Ok(SendableValue::String(text.to_uppercase().into()))
    }))
}

const fn sig(ty: &'static str) -> BuiltinTypeSignature {
    BuiltinTypeSignature { vars: &[], ty }
}

static TEST: Extension = Extension {
    name: "test",
    types: &[COUNTER],
    builtins: &[
        ExtensionBuiltin {
            name: "test_greet",
            signature: sig("string -> string"),
            func: ExtensionFn::Sync(greet),
        },
        ExtensionBuiltin {
            name: "test_counter_new",
            signature: sig("int -> test_counter"),
            func: ExtensionFn::Sync(counter_new),
        },
        ExtensionBuiltin {
            name: "test_counter_next",
            signature: sig("test_counter -> int"),
            func: ExtensionFn::Sync(counter_next),
        },
        ExtensionBuiltin {
            name: "test_shout",
            signature: sig("string -> string"),
            func: ExtensionFn::Async(shout),
        },
    ],
    modules: &[(
        "Test.Greet",
        "structure Greet = struct\n  fun hello name = test_greet name\nend\n",
    )],
    requires: &[],
    configure,
};

const LINKED: &[&Extension] = &[&TEST];

#[test]
fn provider_schema_requires_exact_owner_and_checked_dispatch() {
    use hiko_vm::extension::provider::GITHUB_ISSUE_LIST;
    static WRONG_OWNER: Extension = Extension {
        name: "github_issue",
        builtins: &[ExtensionBuiltin {
            name: "github_issue_list",
            signature: sig(GITHUB_ISSUE_LIST),
            func: ExtensionFn::Async(shout),
        }],
        ..TEST
    };
    static WRONG_RESULT: Extension = Extension {
        name: "github",
        builtins: &[ExtensionBuiltin {
            name: "github_issue_list",
            signature: sig("string -> string"),
            func: ExtensionFn::Async(shout),
        }],
        ..TEST
    };
    static SYNC: Extension = Extension {
        name: "github",
        builtins: &[ExtensionBuiltin {
            name: "github_issue_list",
            signature: sig(GITHUB_ISSUE_LIST),
            func: ExtensionFn::Sync(greet),
        }],
        ..TEST
    };
    for extension in [&WRONG_OWNER, &WRONG_RESULT, &SYNC] {
        let error = Extension::validate_linked(&[extension]).unwrap_err();
        assert!(error.contains("invalid provider schema"), "{error}");
    }
}

#[test]
fn natural_positive_sync_and_async_declarations_cannot_be_configured() {
    static SYNC: Extension = Extension {
        builtins: &[ExtensionBuiltin {
            name: "bad_sync",
            signature: sig("natural -> int"),
            func: ExtensionFn::Sync(greet),
        }],
        ..TEST
    };
    static ASYNC: Extension = Extension {
        builtins: &[ExtensionBuiltin {
            name: "bad_async",
            signature: sig("int -> positive list"),
            func: ExtensionFn::Async(shout),
        }],
        ..TEST
    };
    for ext in [&SYNC, &ASYNC] {
        let error = hiko_vm::builder::VMBuilder::new_with_host(
            common::compile_source("val x = 1"),
            TRUSTED,
        )
        .with_extension(ext, &toml::Value::Table(Default::default()))
        .err()
        .unwrap();
        assert!(error.contains("reserved for core"), "{error}");
    }
}
const TRUSTED: hiko_vm::extension::NativeHost = hiko_vm::extension::NativeHost::Trusted {
    max_live_calls: 8,
    max_calls: 100,
};

fn parse(source: &str) -> hiko_syntax::ast::Program {
    let tokens = hiko_syntax::lexer::Lexer::new(source, 0)
        .tokenize()
        .expect("lex");
    hiko_syntax::parser::Parser::new(tokens)
        .parse_program()
        .expect("parse")
}

fn compile(source: &str, config: &RunConfig) -> Result<CompiledProgram, CompileError> {
    let configured = config.configured_extensions(LINKED).expect("linked");
    let options = ModuleLoaderOptions {
        extensions: Extension::compile_surface(&configured),
        ..common::hermetic_loader_options()
    };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("inline.hml");
    Compiler::compile_file_with_options(parse(source), &path, options).map(|(program, _)| program)
}

fn config(extra: &str) -> RunConfig {
    RunConfig::from_toml(&format!(
        "[capabilities.stdio.println]\nenabled = true\n[capabilities.int.to_string]\nenabled = true\n{extra}"
    ))
    .expect("config")
}

const CONFIGURED: &str = "[extensions.test]\nprefix = \"hi \"\n";

#[test]
fn sync_builtin_module_and_host_resource() {
    let config = config(CONFIGURED);
    let program = compile(
        r#"import Test.Greet
import Std.Int
import Std.Stdio
val _ = Stdio.println (Greet.hello "ada")
val c = test_counter_new 41
val _ = test_counter_next c
val _ = Stdio.println (Int.to_string (test_counter_next c))
val _ = Stdio.println (test_shout "quiet")"#,
        &config,
    )
    .expect("compile");
    let mut vm = config
        .build_vm_with_extensions(program, LINKED, TRUSTED)
        .expect("build");
    vm.enable_output_capture();
    vm.run().expect("run");
    assert_eq!(vm.get_output(), ["hi ada\n", "42\n", "QUIET\n"]);
}

#[test]
fn unconfigured_extension_is_unknown_to_the_compiler() {
    let config = config("");
    let err = compile(r#"val _ = test_greet "ada""#, &config).unwrap_err();
    assert!(
        format!("{err:?}").contains("unbound variable: test_greet"),
        "{err:?}"
    );
    let err = compile("import Test.Greet\nval x = 1", &config).unwrap_err();
    assert!(format!("{err:?}").contains("Test"), "{err:?}");
}

#[test]
fn table_for_an_extension_not_in_the_build_is_an_error() {
    let config = config("[extensions.missing]\n");
    let err = config.configured_extensions(LINKED).unwrap_err();
    assert!(
        err.contains("extension 'missing' is not in this build"),
        "{err}"
    );
}

#[test]
fn configure_error_stops_the_build() {
    let config = config("[extensions.test]\nprefix = 3\n");
    let program = compile("val x = 1", &config).expect("compile");
    let err = config
        .build_vm_with_extensions(program, LINKED, TRUSTED)
        .err()
        .expect("configure must fail");
    assert!(
        err.contains("extensions.test: expected a string `prefix`"),
        "{err}"
    );
}

#[test]
fn extension_host_resources_count_against_their_kind_limit() {
    let config = config(&format!(
        "{CONFIGURED}[limits.host_resources]\ntest_counter = 1\n"
    ));
    let program = compile(
        "val a = test_counter_new 1\nval b = test_counter_new 2",
        &config,
    )
    .expect("compile");
    let mut vm = config
        .build_vm_with_extensions(program, LINKED, TRUSTED)
        .expect("build");
    let err = vm.run().unwrap_err();
    assert!(err.message.contains("test_counter"), "{}", err.message);
}

#[test]
fn async_builtin_and_state_in_a_child_under_the_runtime() {
    let config = config(&format!(
        "{CONFIGURED}[capabilities.fiber.spawn]\nenabled = true\n\
         [capabilities.fiber.join_or_fail]\nenabled = true\n[capabilities.fiber.join]\nenabled = true\n"
    ));
    let program = compile(
        r#"import Std.Fiber
import Std.Stdio
val child = Fiber.spawn (fn () => test_shout (test_greet "bob"))
val _ = Stdio.println (Fiber.join_or_fail child)"#,
        &config,
    )
    .expect("compile");
    let mut vm = config
        .build_vm_with_extensions(program, LINKED, TRUSTED)
        .expect("build");
    let sink = Arc::new(Captured::default());
    vm.set_output_sink(sink.clone());
    let runtime = ThreadedRuntime::new(2);
    let pid = runtime.spawn_root_vm(vm);
    runtime.run_to_completion().expect("run");
    assert!(runtime.failure(pid).is_none(), "{:?}", runtime.failure(pid));
    assert_eq!(*sink.0.lock().unwrap(), "HI BOB\n");
}

#[test]
fn provider_proj_imports_resolve_only_within_the_owning_package() {
    static LOCAL: Extension = Extension {
        modules: &[
            ("Test.Helper", "structure Helper = struct val n = 42 end"),
            (
                "Test.Main",
                "import Proj.Helper
structure Main = struct val n = Helper.n end",
            ),
        ],
        ..TEST
    };
    static MISSING: Extension = Extension {
        modules: &[
            ("Test.Main", "import Proj.Helper"),
            ("Other.Helper", "val n = 42"),
        ],
        ..TEST
    };
    static INVALID_REQUIREMENT: Extension = Extension {
        requires: &["Proj.Helper"],
        ..TEST
    };
    let error = Extension::validate_linked(&[&INVALID_REQUIREMENT]).unwrap_err();
    assert!(error.contains("reserved package name 'Proj'"), "{error}");
    let error = Extension::validate_linked(&[&MISSING]).unwrap_err();
    assert!(error.contains("Test.Main imports Proj.Helper"), "{error}");
    let config = config(CONFIGURED);
    let selected = config
        .configured_extensions(&[&LOCAL])
        .expect("local import");
    assert!(LOCAL.undeclared_imports().unwrap().is_empty());
    let (program, _) = Compiler::compile_with_options(
        parse(
            "import Test.Main
val n : Int = Main.n",
        ),
        ModuleLoaderOptions {
            extensions: Extension::compile_surface(&selected),
            ..Default::default()
        },
    )
    .unwrap();
    let mut vm = config
        .build_vm_with_extensions(program, &[&LOCAL], TRUSTED)
        .unwrap();
    vm.run().unwrap();
}

#[test]
fn an_import_missing_from_requires_is_an_error_naming_the_module() {
    // A module that imports a library module its extension does not list.
    static UNDECLARED: Extension = Extension {
        name: "undeclared",
        types: &[],
        builtins: &[],
        modules: &[(
            "Undeclared.M",
            "import Std.List\nstructure M = struct\n  val n = 1\nend\n",
        )],
        requires: &[],
        configure,
    };
    assert_eq!(
        UNDECLARED.undeclared_imports(),
        Ok(vec!["Undeclared.M imports Std.List".to_string()])
    );
    let config = RunConfig::from_toml("[extensions.undeclared]\n").expect("config");
    let error = config.configured_extensions(&[&UNDECLARED]).unwrap_err();
    assert!(error.contains("Undeclared.M imports Std.List"), "{error}");
    // The compiler must also check surfaces supplied directly by embedders.
    let options = ModuleLoaderOptions {
        extensions: Extension::compile_surface(&[&UNDECLARED]),
        ..Default::default()
    };
    let err = Compiler::compile_with_options(parse("import Undeclared.M"), options)
        .map(|_| ())
        .expect_err("undeclared import");
    assert_eq!(
        format!("{err:?}"),
        format!(
            "Codegen({:?})",
            "module Undeclared.M of extension 'undeclared' imports Std.List, which the extension does not list in its requires; add it to requires in the extension's Extension"
        )
    );
}

#[test]
fn undeclared_imports_finds_an_import_inside_a_let() {
    static IN_LET: Extension = Extension {
        name: "in_let",
        types: &[],
        builtins: &[],
        modules: &[("InLet.M", "val n = let import Std.List.Nested in 1 end\n")],
        requires: &[],
        configure,
    };
    assert_eq!(
        IN_LET.undeclared_imports(),
        Ok(vec!["InLet.M imports Std.List.Nested".to_string()])
    );
    let error = Extension::validate_linked(&[&IN_LET]).unwrap_err();
    assert!(error.contains("import must come before"), "{error}");
    static TOP: Extension = Extension {
        modules: &[("InLet.M", "import Std.List.Nested\nval n = 1")],
        requires: &["Std.List"],
        ..IN_LET
    };
    let error = Extension::validate_linked(&[&TOP]).unwrap_err();
    assert!(error.contains("InLet.M imports Std.List.Nested"), "{error}");
}

#[test]
fn linked_policy_keys_are_not_hiko_identifiers() {
    static SIGNAL: Extension = Extension {
        name: "fixture-signal",
        ..TEST
    };
    for (policy, expected) in [("", 0), ("[extensions.fixture-signal]", 1)] {
        let config = RunConfig::from_toml(policy).unwrap();
        assert_eq!(
            config.configured_extensions(&[&SIGNAL]).unwrap().len(),
            expected
        );
    }
}

#[test]
fn linked_identifiers_cannot_be_hiko_keywords() {
    static INVALID: Extension = Extension {
        builtins: &[ExtensionBuiltin {
            name: "if",
            ..TEST.builtins[0]
        }],
        ..TEST
    };
    let error = Extension::validate_linked(&[&INVALID]).unwrap_err();
    assert!(error.contains("'if'"), "{error}");
}

#[test]
fn linked_builtin_cannot_shadow_a_core_name_even_when_disabled() {
    static COLLISION: Extension = Extension {
        builtins: &[ExtensionBuiltin {
            name: "regex_match",
            signature: sig("string -> string"),
            func: ExtensionFn::Sync(greet),
        }],
        ..TEST
    };
    let error = Extension::validate_linked(&[&COLLISION]).unwrap_err();
    assert!(
        error.contains("'regex_match' is already defined"),
        "{error}"
    );
}

#[test]
fn linked_callback_must_have_a_function_type() {
    static INVALID: Extension = Extension {
        builtins: &[ExtensionBuiltin {
            name: "ext_constant",
            signature: sig("int"),
            func: ExtensionFn::Sync(greet),
        }],
        ..TEST
    };
    let error = Extension::validate_linked(&[&INVALID]).unwrap_err();
    assert!(error.contains("expected a function type"), "{error}");
}

#[test]
fn linked_module_name_must_be_importable() {
    static BAD_NAME: Extension = Extension {
        modules: &[("Test.Gre'et", "structure Greet = struct end")],
        ..TEST
    };
    static BAD_REQUIREMENT: Extension = Extension {
        requires: &["Std.Res'ult"],
        ..TEST
    };
    let error = Extension::validate_linked(&[&BAD_REQUIREMENT]).unwrap_err();
    assert!(error.contains("Std.Res'ult"), "{error}");
    let error = Extension::validate_linked(&[&BAD_NAME]).unwrap_err();
    assert!(error.contains("Test.Gre'et"), "{error}");
}

#[test]
fn linked_requirement_cannot_fill_a_missing_module_in_the_same_package() {
    static MISSING: Extension = Extension {
        modules: &[("Test.Main", "import Test.Helper")],
        requires: &["Test.Helper"],
        ..TEST
    };
    let error = Extension::validate_linked(&[&MISSING]).unwrap_err();
    assert!(error.contains("Test.Helper"), "{error}");
}

#[test]
fn a_linked_provider_cannot_substitute_for_a_required_library() {
    static CONSUMER: Extension = Extension {
        name: "consumer",
        modules: &[("Consumer.Main", "import Test.Greet")],
        requires: &["Test.Greet"],
        builtins: &[],
        types: &[],
        configure,
    };
    Extension::validate_linked(&[&CONSUMER]).unwrap();
    let error = Extension::validate_linked(&[&CONSUMER, &TEST]).unwrap_err();
    assert!(error.contains("Test.Greet"), "{error}");
}

#[test]
fn malformed_module_is_rejected_before_selection() {
    static BROKEN: Extension = Extension {
        modules: &[("Test.Broken", "structure Broken = struct val x = end")],
        ..TEST
    };
    let error = RunConfig::default()
        .configured_extensions(&[&BROKEN])
        .map(|_| ())
        .expect_err("invalid linked module");
    assert!(
        error.contains("parse error in 'Test.Broken' at line 1, column "),
        "{error}"
    );
}

#[test]
fn an_extension_module_cannot_use_a_file() {
    static USES_FILE: Extension = Extension {
        name: "uses_file",
        types: &[],
        builtins: &[],
        modules: &[(
            "UsesFile.M",
            "use \"./helper.hml\"\nstructure M = struct\n  val n = 1\nend\n",
        )],
        requires: &[],
        configure,
    };
    let error = Extension::validate_linked(&[&USES_FILE]).unwrap_err();
    assert!(error.contains("use was removed"), "{error}");
    assert_eq!(
        USES_FILE.undeclared_imports(),
        Ok(vec![
            "UsesFile.M uses ./helper.hml; an extension module cannot use a file".to_string()
        ])
    );
    let options = ModuleLoaderOptions {
        extensions: Extension::compile_surface(&[&USES_FILE]),
        ..Default::default()
    };
    let err = Compiler::compile_with_options(parse("import UsesFile.M"), options)
        .map(|_| ())
        .expect_err("a use in an extension module");
    assert_eq!(
        format!("{err:?}"),
        format!(
            "Codegen({:?})",
            "parse error in 'UsesFile.M': use was removed; use import Proj.<Module> for local modules under src/"
        )
    );
}
