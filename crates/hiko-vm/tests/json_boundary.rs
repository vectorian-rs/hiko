#![cfg(feature = "builtin-json")]

mod common;

use std::path::Path;

use hiko_compile::chunk::CompiledProgram;
use hiko_compile::compiler::{CompileError, Compiler};
use hiko_syntax::{lexer::Lexer, parser::Parser};
use hiko_vm::{config::RunConfig, threaded::ThreadedRuntime, vm::VM};

fn compile(source: &str) -> Result<CompiledProgram, CompileError> {
    let program = Parser::new(Lexer::new(source, 0).tokenize().unwrap())
        .parse_program()
        .unwrap();
    let entry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/run/test_std_wrappers.hml");
    Compiler::compile_file_with_options(program, &entry, common::hermetic_loader_options()).map(
        |(program, warnings)| {
            assert!(warnings.is_empty(), "{warnings:?}");
            program
        },
    )
}

#[test]
fn public_json_surface_rejects_unrelated_types() {
    for declaration in [
        "val x : Int = Json.parse \"7\"",
        "val x = Json.to_string (fn (x : Int) => x)",
        "val x = Json.JArray [42]",
    ] {
        let error = compile(&format!("import Std.Json\n{declaration}")).unwrap_err();
        assert!(format!("{error:?}").contains("type mismatch"), "{error:?}");
    }
}

#[test]
#[cfg(feature = "builtin-regex")]
fn typed_json_examples_compile_hermetically() {
    for path in [
        "../../examples/json/json_typed.hml",
        "../../examples/filesystem/io_builtins.hml",
        "../../examples/testing/testing.hml",
    ] {
        common::compile_file_hermetic(path);
    }
}

#[test]
fn json_constructor_aliases_round_trip_on_both_runtimes() {
    let program = compile(
        r#"
        import Std.Json
        import Std.Result
        import __Builtin.Int
        import __Builtin.Stdio
        import __Builtin.Testing
        fun describe value = case value of
            Json.JNull => "null"
          | Json.JBool b => if b then "true" else "false"
          | Json.JInt n => BuiltinInt.to_string n
          | Json.JFloat _ => "float"
          | Json.JStr s => s
          | Json.JArray _ => "array"
          | Json.JObject _ => "object"
        val values = [Json.JNull, Json.JBool true, Json.JInt 42, Json.JFloat 1.5,
                      Json.JStr "text", Json.JArray [Json.JInt 7],
                      Json.JObject [("nested", Json.JArray [Json.JBool false])]]
        fun check xs = case xs of [] => () | value :: rest =>
            let
                val encoded = Json.to_string value
                val decoded : Json.Json = Result.unwrap_or Json.JNull (Result.bind Json.parse encoded)
                val _ = BuiltinTesting.assert_eq (Json.to_string decoded, encoded, "JSON round trip")
                val _ = BuiltinStdio.println (describe decoded)
            in check rest end
        val _ = check values
    "#,
    )
    .unwrap();
    let expected = [
        "null\n", "true\n", "42\n", "float\n", "text\n", "array\n", "object\n",
    ];
    let mut vm = VM::new(program.clone());
    vm.enable_output_capture();
    vm.run().unwrap();
    assert_eq!(vm.get_output(), expected);
    for workers in [1, 4] {
        let runtime = ThreadedRuntime::new(workers);
        runtime.spawn_root(program.clone());
        assert_eq!(runtime.run_to_completion().unwrap(), expected);
    }
}

#[test]
fn trusted_json_converters_ignore_and_restore_user_bindings() {
    let program = compile(
        r#"
        import Std.Json
        import Std.Result
        import __Builtin.Stdio
        import __Builtin.Testing
        fun json_parse (_ : String) = 99
        fun json_to_string (_ : Int) = "user serializer"
        val _ = BuiltinTesting.assert_eq (Result.bind Json.to_string (Json.parse "[7]"), Result.Ok "[7]", "trusted converters")
        val _ = BuiltinTesting.assert_eq (json_parse "ignored", 99, "user parser survives import")
        val _ = BuiltinTesting.assert_eq (json_to_string 1, "user serializer", "user serializer survives import")
        val _ = BuiltinStdio.println "bindings preserved"
    "#,
    )
    .unwrap();
    let mut vm = VM::new(program.clone());
    vm.enable_output_capture();
    vm.run().unwrap();
    assert_eq!(vm.get_output(), ["bindings preserved\n"]);
    for workers in [1, 4] {
        let runtime = ThreadedRuntime::new(workers);
        runtime.spawn_root(program.clone());
        assert_eq!(
            runtime.run_to_completion().unwrap(),
            ["bindings preserved\n"]
        );
    }
}

#[test]
fn malformed_json_reports_position() {
    let program=compile(r#"import Std.Json
        import Std.Result
        import __Builtin.Testing
        val _ = BuiltinTesting.assert_eq (Json.parse "{bad", Result.Err (Json.InvalidSyntax {line=1,column=2}), "position")"#).unwrap();
    VM::new(program).run().unwrap();
}

#[test]
fn json_wrappers_cannot_enable_denied_converters() {
    let program = compile("import Std.Json\nimport Std.Result\nval s = Result.bind Json.to_string (Json.parse \"null\")").unwrap();
    let names = [
        ("parse", "json_parse"),
        ("to_string", "json_to_string"),
        ("get", "json_get"),
        ("keys", "json_keys"),
        ("length", "json_length"),
    ];
    for (denied_leaf, denied) in [("parse", "json_parse"), ("to_string", "json_to_string")] {
        let config = names
            .iter()
            .filter(|&&(leaf, _)| leaf != denied_leaf)
            .map(|(leaf, _)| format!("[capabilities.json.{leaf}]\nenabled = true\n"))
            .collect::<String>();
        let config = RunConfig::from_toml(&config).unwrap();
        assert!(!config.enabled_builtin_names().contains(denied));
        let error = config.build_vm(program.clone()).run().unwrap_err();
        let message = format!("{error:?}");
        assert!(
            message.contains(denied) && message.contains("undefined global"),
            "{message}"
        );
    }
}
