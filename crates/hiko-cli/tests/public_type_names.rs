//! Compile real pinned Std modules without a registry or shared cache.
#![cfg(all(
    feature = "builtin-all",
    feature = "cli-lock",
    feature = "loader-named-imports"
))]

mod common;

use std::{fs, process::Command};

fn check(source: &str, error: Option<&str>) {
    let root = std::env::temp_dir().join(format!(
        "hiko-types-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir(&root).unwrap();
    common::write_project(
        &root,
        &[
            "Bytes", "Dict", "Either", "Env", "Fiber", "Float32", "Int32", "Json", "List", "Log",
            "Natural", "Option", "Random", "Result", "Set", "Stdio", "System", "Time", "Word32",
        ],
        source,
        "[capabilities.fiber.spawn]\nenabled = true\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_hiko-cli"))
        .current_dir(&root)
        .args(["check", "main.hml"])
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.success(),
        error.is_none(),
        "{source}\n{stderr}"
    );
    if let Some(expected) = error {
        assert!(stderr.contains(expected), "{source}\n{stderr}");
    }
}

#[test]
fn selective_and_qualified_names() {
    check(
        r#"import Std.Int32 (type Int32)
import Std.Word32 (type Word32)
import Std.Float32 (type Float32)
import Std.Json (type Json)
import Std.Log (type Level, type Logger)
import Std.Result
import Std.System

fun expect result = Result.unwrap_or_else (fn _ => System.panic "unexpected input error") result

val count : Int32 = expect (Int32.of_int 42)
val flags : Word32 = expect (Word32.of_word 0w3)
val scale : Float32 = Float32.of_float 1.5
val body : Json = Json.JInt (Int32.to_int count)
val level : Level = Log.Info
val logger : Logger = Log.make (level, "demo")
val _ : Int32.Int32 = count
val _ : Word32.Word32 = flags
val _ : Float32.Float32 = scale
"#,
        None,
    );
    check(
        r#"import Std.Random (type Generator)
import Std.Fiber (type Fiber)
import Std.Dict (type Dict)
import Std.Bytes
import Std.Set (type Set)

val bytes : Bytes = Bytes.of_string "seed"
val gen : Generator = Random.seed bytes
val _ : Random.Generator = gen
val child : Fiber(Int) = Fiber.spawn (fn () => 1)
val pid : Pid(Int) = child
val _ : Fiber.Fiber(Int) = pid
val d : Dict(Int) = Dict.from_list [("x",1)]
val _ : Dict.Dict(Int) = d
val _ : Set = Set.empty ()
"#,
        None,
    );
}

#[test]
fn representations_and_type_parameters_are_checked() {
    for source in [
        "import Std.Int32 (type Int32)\nval x : Int32 = 1",
        "import Std.Word32 (type Word32)\nval x : Word32 = 0w1",
        "import Std.Float32 (type Float32)\nval x : Float32 = 1.0",
        "import Std.Random (type Generator)\nval forge : Rng -> Generator = fn r => r",
        "import Std.Fiber (type Fiber)\nval wrong : Pid(Int) -> Fiber(String) = fn p => p",
        "import Std.Dict (type Dict)\nval d : Dict(String) = Dict.from_list [(\"x\",1)]",
        "import Std.Dict (type Dict)\nimport Std.Set (type Set)\nval forge : Dict(Unit) -> Set = fn d => d",
    ] {
        check(source, Some("type mismatch"));
    }
}

#[test]
fn old_selectors_are_not_exported() {
    for module in [
        "Int32", "Word32", "Float32", "Random", "Fiber", "Dict", "Bytes",
    ] {
        check(
            &format!("import Std.{module} (type T)\nval x = 1"),
            Some("does not export type 'T'"),
        );
    }
}
