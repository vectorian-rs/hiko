#![cfg(all(feature = "builtin-http", feature = "loader-integrity-blake3"))]

use hiko_compile::compiler::{CompileError, Compiler, ModuleLoaderOptions};
use hiko_syntax::{lexer::Lexer, parser::Parser};
use std::path::Path;

fn check(source: &str) -> Result<(), CompileError> {
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let program = Parser::new(Lexer::new(source, 0).tokenize().unwrap())
        .parse_program()
        .unwrap();
    Compiler::compile_file_with_options(
        program,
        &crate_root.join("http_decode_types.hml"),
        ModuleLoaderOptions {
            local_package_root: Some(crate_root.join("../../libraries")),
            cache_dir: Some(
                std::env::temp_dir().join(format!("hiko-http-decode-test-{}", std::process::id())),
            ),
            ..Default::default()
        },
    )
    .map(|_| ())
}

#[test]
fn decoded_http_body_cannot_take_a_caller_chosen_type() {
    let checks = [
        ("", "Int"),
        #[cfg(feature = "builtin-convert")]
        ("import Std.Int32\n", "Int32.Int32"),
    ];

    for method in ["request_json", "request_msgpack"] {
        for (imports, target) in checks {
            let source = format!(
                "import Http.Client\n{imports}\nimport Std.Result\n\
                 val result : Result.Result(Int * Client.Headers * {target}, Client.Error) = Client.{method} (\"GET\", \"http://127.0.0.1/\", [], \"\")"
            );
            let CompileError::Type(error) = check(&source).expect_err(method) else {
                panic!("{source}: expected a type mismatch");
            };
            assert!(error.message.contains("type mismatch"), "{}", error.message);
            assert!(
                error.message.contains("BuiltinJson.Json"),
                "{}",
                error.message
            );
        }

        // Naming and carrying the canonical type needs no Std.Json import or
        // JSON capability, even when builtin-json is enabled.
        check(&format!(
            "import Http.Client\nimport Std.Result\n\
             val response : Result.Result(Int * Client.Headers * Client.Json, Client.Error) = Client.{method} (\"GET\", \"http://127.0.0.1/\", [], \"\")\n\
             val result : Result.Result(Int * List(String * Bytes) * BuiltinJson.Json, Client.Error) = response"
        ))
        .unwrap();
    }
}
