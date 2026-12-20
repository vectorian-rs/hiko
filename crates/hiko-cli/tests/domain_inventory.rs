//! Guard both sides of the public/native boundary. Calls with literals alone
//! cannot distinguish an Int parameter from a constrained one.
#![cfg(all(feature = "builtin-all", feature = "loader-integrity-blake3"))]

use hiko_builtin_meta::{NativeType, builtin_type_signatures};
use hiko_compile::compiler::{Compiler, ModuleLoaderOptions};
use hiko_syntax::{lexer::Lexer, parser::Parser};
use std::path::Path;

fn has_integer(ty: &NativeType<'_>) -> bool {
    match ty {
        NativeType::Named(name) => matches!(*name, "int" | "natural" | "positive"),
        NativeType::Var(_) => false,
        NativeType::Tuple(fields) | NativeType::App(_, fields) => fields.iter().any(has_integer),
        NativeType::Arrow(input, output) => has_integer(input) || has_integer(output),
    }
}

#[test]
fn domain_inventory_native() {
    let mut signatures = Vec::new();
    for (name, signature) in builtin_type_signatures() {
        let ty = NativeType::parse(signature.ty).unwrap_or_else(|e| panic!("{name}: {e}"));
        if has_integer(&ty) {
            signatures.push(format!("{name}: {}", signature.ty));
        }
    }
    signatures.sort_unstable();
    let actual = signatures.join("\n");
    assert_eq!(actual, include_str!("fixtures/integer_domains.txt").trim());
}

#[test]
fn domain_inventory_facades() {
    let source = r#"
import Std.List
import Std.Dict
import Std.Set
import Std.String
import Std.Bytes
import Std.Json
import Std.Format
import Std.Time
import Std.Fiber
import Std.Random
import Std.Natural
import Std.Positive
import Std.Result (type Result)
import Std.Option (type Option)
import Sre.Health
val _ : List(Int) -> Natural = List.length
val _ : Natural -> List(Int) -> Option(Int) = List.nth
val _ : Natural -> List(Int) -> List(Int) = List.take
val _ : Natural -> List(Int) -> List(Int) = List.drop
val _ : Dict.Dict(String) -> Natural = Dict.size
val _ : Set.Set -> Natural = Set.size
val _ : String -> Natural = String.length
val _ : String -> Natural = String.byte_length
val _ : Bytes -> Natural = Bytes.length
val _ : Natural -> Bytes -> Option(Int) = Bytes.get
val _ : Natural -> Natural -> Bytes -> Result(Bytes, Bytes.Error) = Bytes.slice
val _ : Natural -> Natural -> String -> Result(String, String.Error) = String.substring
val _ : Natural -> Json.PathPart = Json.Index
val _ : Natural -> String -> String = Format.clip
val _ : Natural -> Result(Bytes, RandomError.Error) = Random.entropy
val _ : Natural -> Random.Generator -> Bytes * Random.Generator = Random.bytes
val _ : Positive -> Random.Generator -> Natural * Random.Generator = Random.int_between
val _ : Json.Json -> Result(Natural, Json.Error) = Json.length
val _ : Natural -> Time.Duration = Time.from_ms
val _ : Natural -> Result(Time.Duration, Time.Error) = Time.from_s
val _ : Time.Duration -> Natural = Time.to_ms
val _ : Time.Duration -> Natural = Time.to_s
val _ : Time.Instant -> Int = Time.to_epoch_ms
val _ : Natural * Natural -> Fiber.ChildError = Fiber.HeapObjectLimitExceeded
val _ : Health.Status -> List(Health.Check) -> Natural = Health.count
val _ : Natural -> Positive -> Natural = Natural.div
val _ : Int -> Result(Positive, Positive.Error) = Positive.of_int
"#;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let program = Parser::new(Lexer::new(source, 0).tokenize().unwrap())
        .parse_program()
        .unwrap();
    Compiler::compile_file_with_options(
        program,
        &root.join("domain_inventory.hml"),
        ModuleLoaderOptions {
            local_package_root: Some(root.join("../../libraries")),
            cache_dir: Some(
                std::env::temp_dir().join(format!("hiko-domains-{}", std::process::id())),
            ),
            ..Default::default()
        },
    )
    .unwrap();
}
