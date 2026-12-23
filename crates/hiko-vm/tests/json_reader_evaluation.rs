//! Untimed counters only. See docs/measurements/json-reader-evaluation.md.
#![cfg(all(feature = "builtin-json", feature = "builtin-json-reader"))]
mod common;
use hiko_compile::compiler::Compiler;
use hiko_json::{Limits, OwnedReader};
use hiko_syntax::{lexer::Lexer, parser::Parser};
use hiko_vm::{
    value::Value,
    vm::{RunResult, VM},
};
use serde_json::{Value as Json, json};
use std::path::Path;

const FIXTURES: &str = include_str!("../../../tests/fixtures/json-reader/evaluation.json");
const HELPERS: &str = r#"
import Std.Json
import Std.Option
import Std.JsonReader
import Std.Result
fun lookup (key : String) fields = case fields of [] => Json.JNull | (k,v)::rest => if k = key then v else lookup key rest
fun node path value = case path of [] => value | key::keys => (case value of Json.JObject fields => node keys (lookup key fields) | _ => Json.JNull)
fun answer value = case value of Json.JInt n => if n = 42 then "42" else "wrong" | Json.JNull => "" | _ => "wrong"
fun query path root = case Json.get path root of Result.Ok (Option.Some v) => answer v | Result.Ok Option.None => "" | _ => "wrong"
fun selected path r = case path of [] => (Result.unwrap_or "" (JsonReader.read_json_text r)) | key::keys => let val _ = JsonReader.begin_object r in if (Result.unwrap_or false (JsonReader.find_next_field key r)) then selected keys r else "" end
fun repeat n (expected : String) getone = if n = 0 then true else let val actual = getone () in actual = expected andalso repeat (n - 1) expected getone end
"#;
fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}
fn program(case: &Json, backend: &str) -> String {
    let input = case["input"].as_str().unwrap();
    let path: Vec<&str> = case["path"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    let path_list = format!(
        "[{}]",
        path.iter().map(|p| quote(p)).collect::<Vec<_>>().join(",")
    );
    let strategy = case["strategy"].as_str().unwrap();
    let many = strategy == "repeat" || strategy == "reuse";
    let setup = match backend {
        "adt" | "query" => "val root = Result.unwrap_or Json.JNull (Json.parse input)".to_owned(),
        "reader" if !many => format!(
            "val root = JsonReader.of_string input\n{}",
            if strategy == "few" {
                "val _ = JsonReader.begin_object root"
            } else {
                ""
            }
        ),
        _ => String::new(),
    };
    let get = match backend {
        "query" => format!(
            "query [{}] root",
            path.iter()
                .map(|p| format!("Json.Key {}", quote(p)))
                .collect::<Vec<_>>()
                .join(",")
        ),
        "adt" => format!("answer (node {path_list} root)"),
        "reader" if many => format!(
            "let val r = JsonReader.of_string input val text = selected {path_list} r val _ = JsonReader.finish r in text end"
        ),
        "reader" => format!("selected {path_list} root"),
        _ => unreachable!(),
    };
    let few = match backend {
        "query" => "fun getfield key = query [Json.Key key] root",
        "adt" => "fun getfield key = answer (node [key] root)",
        "reader" => {
            "fun getfield key = if (Result.unwrap_or false (JsonReader.find_next_field key root)) then (Result.unwrap_or \"\" (JsonReader.read_json_text root)) else \"\""
        }
        _ => unreachable!(),
    };
    let access = match strategy {
        "few" => r#"getfield "first" = "42" andalso getfield "middle" = "42" andalso getfield "last" = "42""#.to_owned(),
        "repeat" => format!("repeat {} {} getone", case["n"], quote(case["expected"].as_str().unwrap())),
        "reuse" => format!("repeat {} {} (fn () => saved)", case["n"], quote(case["expected"].as_str().unwrap())),
        _ => format!("getone () = {}", quote(case["expected"].as_str().unwrap())),
    };
    let saved = if strategy == "reuse" {
        "val saved = getone ()"
    } else {
        ""
    };
    let finish = if backend == "reader" && !many {
        "val _ = JsonReader.finish root"
    } else {
        ""
    };
    // Only define getfield when used: the reader's few-field path has an open
    // object, whereas single/nested paths enter containers inside selected.
    format!(
        "{HELPERS}\nval input = {}\n{setup}\nfun getone () = {get}\n{}\n{saved}\nval prepared = true\nval result = {access}\nval accessed = true\n{finish}\n",
        quote(input),
        if strategy == "few" { few } else { "" }
    )
}
fn machine(source: &str) -> VM {
    let ast = Parser::new(Lexer::new(source, 0).tokenize().unwrap())
        .parse_program()
        .unwrap();
    let entry = Path::new(env!("CARGO_MANIFEST_DIR")).join("inline.hml");
    let (program, _) =
        Compiler::compile_file_with_options(ast, &entry, common::hermetic_loader_options())
            .unwrap();
    let mut vm = VM::new(program);
    vm.set_fuel(1_000_000_000);
    vm.set_max_host_work(1_000_000_000);
    vm
}
fn until(vm: &mut VM, marker: &str) {
    // This is a harness stop bound, not a relaxed VM quota. No clocks/timers.
    for _ in 0..2_000_000 {
        if matches!(vm.get_global(marker), Some(Value::Bool(true))) {
            return;
        }
        assert!(
            matches!(vm.run_slice(1), RunResult::Yielded),
            "stopped before {marker}"
        );
    }
    panic!("fixture exceeded marker-step bound: {marker}");
}
fn complete(vm: &mut VM) {
    for _ in 0..2_000_000 {
        match vm.run_slice(1) {
            RunResult::Yielded => {}
            RunResult::Done => return,
            transition => panic!("completion failed: {transition:?}"),
        }
    }
    panic!("fixture exceeded completion-step bound");
}
fn snapshot(vm: &VM) -> Json {
    json!({"fuel":vm.fuel_budget().unwrap().used(),"host":vm.heap().host_work_used(),"live_heap_estimate":vm.heap_live_bytes(),"lifetime_peak_estimate":vm.heap_peak_bytes(),"native_resources":vm.heap().host_resource_count()})
}
#[test]
fn frozen_untimed_query_adt_reader_rows() {
    let fixtures: Json = serde_json::from_str(FIXTURES).unwrap();
    for case in fixtures["cases"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        // Independent fixture syntax/oracle check, not measured VM work.
        let oracle: Json = serde_json::from_str(input).unwrap();
        let paths = if case["strategy"] == "few" {
            vec![vec!["first"], vec!["middle"], vec!["last"]]
        } else {
            vec![
                case["path"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p.as_str().unwrap())
                    .collect(),
            ]
        };
        for path in paths {
            let selected = path.iter().try_fold(&oracle, |value, key| value.get(*key));
            let expected = selected.map_or("", |v| {
                assert_eq!(v.as_i64(), Some(42));
                "42"
            });
            assert_eq!(case["expected"].as_str().unwrap(), expected);
        }
        let mut native = OwnedReader::new(input.into(), Limits::default()).unwrap();
        let capacities = native.capacities();
        native.read_json_text().unwrap();
        native.finish().unwrap();
        assert_eq!(native.capacities(), capacities);
        let native_storage = json!({"scope":"standalone whole-input reader; not additional VM memory","input_bytes":input.len(),"capacities":[capacities.0,capacities.1],"retained_payload_estimate":native.estimated_bytes(),"backend_helpers":native.stats().backend_calls});
        for backend in ["query", "adt", "reader"] {
            let source = program(case, backend);
            let mut vm = machine(&source);
            until(&mut vm, "prepared");
            let setup = snapshot(&vm);
            until(&mut vm, "accessed");
            let access = snapshot(&vm);
            complete(&mut vm); // Resume slices; run() would start another root frame.
            assert!(
                matches!(vm.get_global("result"), Some(Value::Bool(true))),
                "{} n={} backend={backend}",
                case["name"],
                case["n"]
            );
            assert_eq!(vm.heap().host_resource_count(), 0);
            let complete = snapshot(&vm);
            let row = json!({"case":case["name"],"n":case["n"],"strategy":case["strategy"],"backend":backend,"mode":if cfg!(feature="register-vm") {"register-enabled; stack fallback allowed"} else {"stack"},"setup":setup,"access_checkpoint":access,"complete":complete,"access_only":{"fuel":access["fuel"].as_u64().unwrap()-setup["fuel"].as_u64().unwrap(),"host":access["host"].as_u64().unwrap()-setup["host"].as_u64().unwrap()},"native_storage_control":native_storage,"validated_result":true,"timed":false,"unmeasured":["RSS","actual native allocation peaks","phase-local heap peaks","compiler/setup outside VM"]});
            println!("JSON_READER_EVALUATION {row}");
        }
    }
}
