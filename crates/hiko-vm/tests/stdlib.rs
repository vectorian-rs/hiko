mod common;

/// Run a test program and return its captured output.
fn run_hiko_file(path: &str) -> Vec<String> {
    let compiled = common::compile_file_hermetic(path);
    let mut vm = hiko_vm::vm::VM::new(compiled);
    vm.enable_output_capture();
    vm.run()
        .unwrap_or_else(|error| panic!("runtime error in {path}: {error:?}"));
    vm.get_output().to_vec()
}

#[cfg(all(
    feature = "builtin-json",
    feature = "builtin-bytes",
    feature = "builtin-string",
    feature = "builtin-random",
    feature = "builtin-time",
    feature = "builtin-convert"
))]
#[test]
fn constrained_arguments_reject_signed_values_before_execution() {
    for (module, call) in [
        ("Json", "Json.Index"),
        ("Bytes", "Bytes.get"),
        ("Bytes", "Bytes.slice 0"),
        ("String", "String.substring"),
        ("Random", "Random.bytes"),
        ("Random", "Random.entropy"),
        ("Format", "Format.clip"),
        ("Time", "Time.from_ms"),
        ("Time", "Time.from_s"),
        ("Random", "Random.int_between"),
    ] {
        let source = |n: &str| format!("import Std.{module}\nval i : Int = 1\nval _ = {call} {n}");
        compile_thin_source(&source("1")).unwrap();
        let positive = call == "Random.int_between";
        for n in [if positive { "0" } else { "(~1)" }, "i"] {
            let error = compile_thin_source(&source(n)).unwrap_err();
            let expected = if positive { "Positive" } else { "Natural" };
            assert!(error.contains(expected), "{call}: {error}");
        }
    }
}

#[test]
fn list_counts_require_naturals() {
    for op in ["nth", "take", "drop"] {
        let source =
            |n: &str| format!("import Std.List\nval i : Int = 1\nval _ = List.{op} {n} [7]");
        compile_thin_source(&source("1")).unwrap();
        for n in ["(~1)", "i"] {
            let error = compile_thin_source(&source(n)).unwrap_err();
            assert!(error.contains("does not fit Natural"), "{error}");
        }
    }
}

#[cfg(feature = "builtin-dict")]
#[test]
fn test_stdlib_set() {
    run_hiko_file("../../tests/run/test_set.hml");
}

/// Whole fixtures, including input construction and validation. Compare each
/// operation only with itself: these are VM counters, not elapsed times.
#[cfg(feature = "builtin-all")]
#[test]
fn collection_and_report_growth() {
    for op in ["list", "table", "padding", "set"] {
        let mut previous = None;
        for n in [256, 512, 1024] {
            let expression = match op {
                "list" => format!("List.length (List.take {n} (build ({n}, []))) = {n}"),
                "table" => format!("List.length (Report.table (build ({n}, []))) = {}", n + 2),
                "padding" => format!("String.length (Report.pad_right {n} \"é\") = {n}"),
                _ => {
                    // Fixed-width decimal keys in reverse order, with duplicates.
                    format!(
                        "let val keys = names ({n}, []) in same (Set.to_list (Set.from_list (List.append (List.reverse keys) keys)), keys) end"
                    )
                }
            };
            let source = format!(
                r#"import Std.Int
import Std.List
import Std.Option
import Std.Set
import Std.String
import Sre.Health
import Sre.Report
fun build (n,xs) = if n = 0 then xs else build (n-1,("db",Health.Healthy,Option.None,"ok")::xs)
fun names (n,xs) = if n = 0 then xs else names (n-1,Int.to_string (10000+n)::xs)
fun same (xs : List(String),ys) = case (xs,ys) of ([],[]) => true
  | (x::xt,y::yt) => if x = y then same (xt,yt) else false
  | _ => false
val valid = {expression}"#
            );
            let mut vm = hiko_vm::vm::VM::new(common::compile_source_hermetic(&source));
            vm.set_max_work(100_000_000);
            vm.run().unwrap();
            assert!(
                matches!(
                    vm.get_global("valid"),
                    Some(hiko_vm::value::Value::Bool(true))
                ),
                "{op} n={n}"
            );
            let fuel = vm.fuel_budget().unwrap().used();
            let host = vm.heap().host_work_used();
            println!(
                "growth {op} n={n} fuel={fuel} host={host} allocations={}",
                vm.heap().successful_allocations()
            );
            if let Some(prior) = previous {
                assert!(fuel + host <= 3 * prior, "{op} n={n}");
            }
            previous = Some(fuel + host);
        }
    }
}

#[test]
fn test_stdlib_list() {
    run_hiko_file("../../tests/run/test_list.hml");
}

#[test]
fn test_stdlib_stack_safe() {
    run_hiko_file("../../tests/run/test_stdlib_stack_safe.hml");
}

#[test]
fn test_stdlib_option() {
    run_hiko_file("../../tests/run/test_option.hml");
}

#[test]
fn test_stdlib_either() {
    run_hiko_file("../../tests/run/test_either.hml");
}

#[test]
fn test_stdlib_result() {
    run_hiko_file("../../tests/run/test_result.hml");
}

#[test]
fn result_taps_reject_non_unit_callbacks() {
    for (tap, input) in [("tee", "Ok"), ("tee_err", "Err")] {
        let source = |returned| {
            format!(
                "import Std.Result\nval out = Result.{tap} (fn _ => {returned}) (Result.{input} 1)"
            )
        };
        let control = source("()");
        assert!(compile_thin_source(&control).is_ok(), "{control}");
        for returned in ["true", "Result.Ok 2"] {
            let error = compile_thin_source(&source(returned)).unwrap_err();
            assert!(
                error.contains("type mismatch") && error.contains("Unit"),
                "{error}"
            );
        }
    }
}

#[cfg(feature = "builtin-stdio")]
#[test]
fn code_mode_strings() {
    assert_eq!(
        run_hiko_file("../../benchmarks/code_mode_strings.hml"),
        [
            "root/given ok\n",
            "root/default ok\n",
            "mode/regex ok\n",
            "mode/literal ok\n",
            "data/plain ok\n",
            "data/special ok\n",
        ]
    );
}

#[test]
fn test_curried_calls() {
    assert_eq!(
        run_hiko_file("../../tests/run/test_curried_calls.hml"),
        ["1\n", "2\n", "curried call tests passed\n"]
    );
}

#[cfg(all(
    feature = "builtin-process",
    feature = "builtin-convert",
    feature = "builtin-testing"
))]
#[test]
fn natural_positive_arithmetic_and_fiber_transfer() {
    let compiled = common::compile_file_hermetic("../../tests/run/test_natural_positive.hml");
    let mut runtime = hiko_vm::runtime::Runtime::new();
    runtime.spawn_root(compiled);
    runtime
        .run_to_completion()
        .expect("integer domain assertions");
}

#[cfg(feature = "builtin-stdio")]
#[test]
fn range_case_evaluates_once_and_preserves_values() {
    let program = common::compile_source_hermetic(
        r#"import Std.Stdio
        type Least = Int range Int.min .. Int.min
        type Greatest = Int range Int.max .. Int.max
        type Octet = Int range 0 .. 255
        val hi = 9223372036854775807
        val lo = ~hi - 1
        fun observe label n = let val _ = Stdio.println label in n end
        fun add label n = case observe label n of b in Octet => (true, b + 1) | bad => (false, bad)
        fun least n = case n of b in Least => b = lo | _ => false
        fun greatest n = case n of b in Greatest => b = hi | _ => false
        val values = (add "low" 0, add "high" 255, add "below" lo, add "above" 256)
        val correct = values = ((true, 1), (true, 256), (false, lo), (false, 256))
          andalso least lo andalso greatest hi
          andalso not (least (lo + 1)) andalso not (greatest (hi - 1))"#,
    );
    let mut vm = hiko_vm::vm::VM::new(program);
    vm.enable_output_capture();
    vm.run().unwrap();
    assert_eq!(vm.get_output(), ["low\n", "high\n", "below\n", "above\n"]);
    assert!(matches!(
        vm.get_global("correct"),
        Some(hiko_vm::value::Value::Bool(true))
    ));
}

#[test]
fn natural_positive_arithmetic_stops_on_overflow() {
    for (op, rhs, reason) in [("add", 1, "addition"), ("mul", 2, "multiplication")] {
        let source = format!("import Std.Natural\nval _ = Natural.{op} 9223372036854775807 {rhs}");
        let err = run_thin_source(&source, "").unwrap_err();
        assert!(
            err.contains(&format!("integer overflow ({reason})")),
            "{err}"
        );
    }
}

#[test]
fn test_closed_records() {
    let compiled = common::compile_file_hermetic("../../tests/run/test_records.hml");
    let mut runtime = hiko_vm::runtime::Runtime::new();
    runtime.spawn_root(compiled);
    let output = runtime.run_to_completion().expect("record assertions");
    assert_eq!(output, ["1\n", "2\n", "record tests passed\n"]);
}

#[test]
fn record_arity_255_and_last_field_fit_the_product_encoding() {
    let fields = (0..255)
        .rev()
        .map(|i| format!("f{i:03} = {i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!("val r = {{{fields}}} val last = r.f254");
    let program = common::compile_source(&source);
    let mut vm = hiko_vm::vm::VM::new(program);
    vm.run().unwrap();
    assert!(matches!(
        vm.get_global("last"),
        Some(hiko_vm::value::Value::Int(254))
    ));
}

#[test]
fn stream_clock_and_log_public_types_and_private_helpers() {
    let imports =
        "import Std.Time\nimport Std.Option\nimport Std.Result\nimport Std.Log\nimport Std.Stdio\n";
    compile_thin_source(&format!("{imports}
val now : Unit -> Result.Result(Time.Instant, Time.Error) = Time.now
val wait : Time.Duration -> Result.Result(Unit, Time.Error) = Time.sleep
val diff : Time.Instant * Time.Instant -> Result.Result(Option.Option(Time.Duration), Time.Error) = Time.diff
val read : Unit -> Result.Result(Option.Option(String), Stdio.Error) = Stdio.read_line
val write : String -> Result.Result(Unit, Stdio.Error) = Stdio.println
val warn : Log.Logger -> String -> Result.Result(Unit, Log.Error) = Log.warn")).expect("canonical stream and clock outcomes");
    for private in [
        "Time.Dur",
        "Log.pad_right",
        "Log.two",
        "Log.concat",
        "Log.civil",
        "Log.timestamp",
        "Log.field_parts",
        "Log.now_ms",
        "Log.deliver",
    ] {
        assert!(
            compile_thin_source(&format!("{imports}val hidden = {private}")).is_err(),
            "exposed {private}"
        );
    }
    assert!(compile_thin_source(&format!("{imports}val bad : Time.Duration = ~1")).is_err());
}

#[test]
fn test_stdlib_time() {
    run_hiko_file("../../tests/run/test_time.hml");
}

#[cfg(feature = "builtin-date")]
#[test]
fn sealed_calendar_types_cross_the_module_boundary_without_constructors() {
    let imports = "import Std.Date\nimport Std.Time\nimport Std.Result\n";
    compile_thin_source(&format!(
        "{imports}
val zone : Date.Timezone = Date.utc
val parsed : Result.Result(Date.Date, Date.Error) = Date.from_instant (Time.Instant 0, zone)
val convert : Date.Date -> Result.Result(Time.Instant, Date.Error) = Date.to_instant"
    ))
    .expect("public date and timezone types");
    for private in [
        "val invalid = Date.Dt \"bad\"",
        "val invalid = Date.Tz \"bad\"",
        "val invalid : Date.ZoneRep = Date.utc",
        "val invalid : Date.DateRep = Date.utc",
        "val invalid : Date.Date = \"bad\"",
        "val invalid : Date.Timezone = \"bad\"",
    ] {
        assert!(
            compile_thin_source(&format!("{imports}{private}")).is_err(),
            "accepted {private}"
        );
    }
}

#[cfg(feature = "builtin-date")]
#[test]
fn test_stdlib_date() {
    run_hiko_file("../../tests/run/test_date.hml");
}

#[cfg(all(feature = "builtin-json", feature = "builtin-regex"))]
#[test]
fn test_stdlib_wrappers() {
    run_hiko_file("../../tests/run/test_std_wrappers.hml");
}

#[test]
fn test_numeric_module_examples() {
    run_hiko_file("../../examples/numerics/numeric_modules.hml");
}

#[test]
fn test_sre_health_and_report() {
    run_hiko_file("../../tests/run/test_sre.hml");
}

#[test]
fn test_stdlib_log() {
    run_hiko_file("../../tests/run/test_log.hml");
}

// Format imports the numeric and string bridges; the runtime policy below
// still grants only string.join, not those bridges' unused peers.
#[cfg(all(feature = "builtin-convert", feature = "builtin-string"))]
#[test]
fn format_join_forwarders_preserve_text_and_empty_inputs() {
    let source = r#"
import Std.Format
val result =
  (Format.row [], Format.row ["a"], Format.row ["a", "b"], Format.row ["é", "λ"],
   Format.lines [], Format.lines ["a"], Format.lines ["a", "b"], Format.lines ["a", "", "λ"])
  = ("", "a", "a  b", "é  λ", "", "a", "a\nb", "a\n\nλ")
"#;
    let program = compile_thin_source(source).unwrap();
    let config =
        hiko_vm::config::RunConfig::from_toml("[capabilities.string.join]\nenabled = true\n")
            .unwrap();
    let mut vm = config.build_vm(program).unwrap();
    vm.run().unwrap();
    assert!(matches!(
        vm.get_global("result"),
        Some(hiko_vm::value::Value::Bool(true))
    ));
}

#[cfg(all(feature = "builtin-convert", feature = "builtin-string"))]
#[test]
fn format_join_forwarders_need_only_the_invoked_policy_leaf() {
    run_thin_source("import Std.Format\nval x = 1", "").unwrap();
    for call in ["Format.row [\"a\", \"b\"]", "Format.lines [\"a\", \"b\"]"] {
        let source = format!("import Std.Format\nval x = {call}");
        run_thin_source(&source, "[capabilities.string.join]\nenabled = true\n").unwrap();
        let denied = run_thin_source(&source, "").unwrap_err();
        assert!(denied.contains("undefined global: string_join"), "{denied}");
    }
}

fn compile_thin_source(source: &str) -> Result<hiko_compile::chunk::CompiledProgram, String> {
    let tokens = hiko_syntax::lexer::Lexer::new(source, 0)
        .tokenize()
        .map_err(|e| format!("{e:?}"))?;
    let program = hiko_syntax::parser::Parser::new(tokens)
        .parse_program()
        .map_err(|e| format!("{e:?}"))?;
    compile_thin_program(program).map_err(|e| format!("{e:?}"))
}

fn compile_thin_program(
    program: hiko_syntax::ast::Program,
) -> Result<hiko_compile::chunk::CompiledProgram, hiko_compile::compiler::CompileError> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/run/test_thin_modules.hml");
    hiko_compile::compiler::Compiler::compile_file_with_options(
        program,
        &path,
        common::hermetic_loader_options(),
    )
    .map(|(program, _)| program)
}

fn run_thin_source(source: &str, policy: &str) -> Result<(), String> {
    let program = compile_thin_source(source)?;
    let config = hiko_vm::config::RunConfig::from_toml(policy)?;
    config.build_vm(program)?.run().map_err(|e| e.message)
}

#[cfg(all(
    feature = "builtin-convert",
    feature = "builtin-path",
    feature = "builtin-system",
    feature = "builtin-testing"
))]
#[test]
fn test_stdlib_thin_modules() {
    // This mixed fixture imports Stdio and explicitly passes Int.abs to Result.bind.
    // Unlike the leaf-only conversions below it must not compile without math.
    if cfg!(all(feature = "builtin-stdio", feature = "builtin-math")) {
        run_hiko_file("../../tests/run/test_thin_modules.hml");
    } else {
        let source = include_str!("../../../tests/run/test_thin_modules.hml");
        let error = compile_thin_source(source).unwrap_err();
        let missing = if cfg!(feature = "builtin-stdio") {
            "builtin-math"
        } else {
            "builtin-stdio"
        };
        assert!(error.contains(missing), "{error}");
    }
}

#[cfg(feature = "builtin-convert")]
#[test]
fn thin_conversions_need_only_the_invoked_policy_leaf() {
    let cases = [
        ("Int", "to_string 7", "int_to_string"),
        ("Int", "of_string \"7\"", "string_to_int"),
        ("Float", "of_int 7", "int_to_float"),
        ("Float", "to_string 7.0", "float_to_string"),
        ("Char", "of_int 65", "int_to_char"),
        ("Char", "to_int #\"A\"", "char_to_int"),
        ("Word", "of_int 7", "int_to_word"),
        ("Word", "to_int 0w7", "word_to_int"),
        ("Word", "of_string \"7\"", "string_to_word"),
        ("Word", "to_string 0w7", "word_to_string"),
    ];
    for (module, call, leaf) in cases {
        run_thin_source(&format!("import Std.{module}\nval x = 1"), "")
            .unwrap_or_else(|e| panic!("{module} import: {e}"));
        let source = format!("import Std.{module}\nval x = {module}.{call}");
        let policy = format!(
            "[capabilities.{}.{}]\nenabled = true\n",
            module.to_lowercase(),
            call.split_whitespace().next().unwrap()
        );
        run_thin_source(&source, &policy).unwrap_or_else(|e| panic!("{leaf}: {e}"));
        let denied = run_thin_source(&source, "").unwrap_err();
        assert!(
            denied.contains(&format!("undefined global: {leaf}")),
            "{denied}"
        );
    }
}

#[cfg(feature = "builtin-convert")]
#[test]
fn thin_conversion_errors_match_native_outcomes() {
    let policy = [
        "char.of_int",
        "word.of_int",
        "word.to_int",
        "int.of_string",
        "word.of_string",
    ]
    .map(|key| format!("[capabilities.{key}]\nenabled = true\n"))
    .join("");
    for (module, wrapper, raw) in [
        ("Char", "Char.of_int (~1)", "BuiltinChar.of_int (~1)"),
        ("Char", "Char.of_int 55296", "BuiltinChar.of_int 55296"),
        (
            "Char",
            "Char.of_int 4294967361",
            "BuiltinChar.of_int 4294967361",
        ),
        ("Word", "Word.of_int (~1)", "BuiltinWord.of_int (~1)"),
        (
            "Word",
            "Word.to_int 0w18446744073709551615",
            "BuiltinWord.to_int 0w18446744073709551615",
        ),
        (
            "Word",
            "Word.of_string \"invalid\"",
            "BuiltinWord.of_string \"invalid\"",
        ),
        (
            "Word",
            "Word.of_string \"18446744073709551616\"",
            "BuiltinWord.of_string \"18446744073709551616\"",
        ),
        (
            "Word",
            "Word.of_string \"   \"",
            "BuiltinWord.of_string \"   \"",
        ),
        (
            "Int",
            "Int.of_string \"   \"",
            "BuiltinInt.of_string \"   \"",
        ),
        (
            "Int",
            "Int.of_string \"invalid\"",
            "BuiltinInt.of_string \"invalid\"",
        ),
        (
            "Int",
            "Int.of_string \"9223372036854775808\"",
            "BuiltinInt.of_string \"9223372036854775808\"",
        ),
    ] {
        let source = format!(
            "import Std.{module}\nimport Std.Result\nval _ = if Result.is_err ({wrapper}) then 1 else 1 / 0"
        );
        run_thin_source(&source, &policy).unwrap_or_else(|e| panic!("{wrapper}: {e}"));

        // Inspect the native outcome independently: an ownerless fixture
        // cannot import the project's Std.Result to destructure it.
        use hiko_vm::value::{HeapObject, Value};
        let program = common::native::compile_native(&format!(
            "import __Builtin.{module}\nval outcome = {raw}"
        ));
        let mut vm = hiko_vm::config::RunConfig::from_toml(&policy)
            .unwrap()
            .build_vm(program)
            .unwrap();
        vm.run().unwrap();
        let Some(Value::Heap(value)) = vm.get_global("outcome") else {
            panic!("{raw}")
        };
        assert!(
            matches!(
                vm.heap().get(*value),
                Ok(HeapObject::Data {
                    tag: hiko_builtin_meta::RESULT_ERR_TAG,
                    ..
                })
            ),
            "{raw}"
        );
    }
}

#[cfg(feature = "builtin-convert")]
#[test]
fn existing_width_modules_keep_empty_policy_behavior() {
    for (module, expression) in [
        (
            "Int32",
            "(case Int32.of_int 3 of Result.Ok n => Int32.to_int n = 3 | Result.Err _ => false)",
        ),
        (
            "Word32",
            "(case Word32.of_int 3 of Result.Ok n => Word32.to_int n = 3 | Result.Err _ => false)",
        ),
        ("Float32", "Float32.to_float (Float32.of_float 3.0) = 3.0"),
    ] {
        // Division by zero fails the run under the empty policy, which grants
        // no capability for a panic builtin.
        let source = format!(
            "import Std.Result\nimport Std.{module}\nval x = if {expression} then 1 else 1 / 0"
        );
        run_thin_source(&source, "").unwrap_or_else(|e| panic!("{module}: {e}"));
    }
}

#[cfg(feature = "builtin-path")]
#[test]
fn thin_path_import_defers_permission_until_call() {
    run_thin_source("import Std.Path\nval x = 1", "").unwrap();
    let source = "import Std.Path\nval x = Path.join (\"a\", \"b\")";
    let denied = run_thin_source(source, "").unwrap_err();
    assert!(denied.contains("undefined global: path_join"), "{denied}");
    run_thin_source(source, "[capabilities.path.join]\nenabled = true").unwrap();
}

#[cfg(all(feature = "builtin-convert", not(feature = "builtin-math")))]
#[test]
fn cached_conversions_emit_no_math_dependencies() {
    let source = "import Std.Int\nimport Std.Float\nimport Std.Int (to_string)\nimport Std.Float (of_int)\nval x = (to_string 7, of_int 7)";
    let program = compile_thin_source(source).unwrap();
    for name in ["abs_int", "abs_float", "ceil", "floor", "sqrt"] {
        assert!(!program.globals.iter().any(|global| &**global == name));
    }
    run_thin_source(
        source,
        "[capabilities.int.to_string]\nenabled = true\n[capabilities.float.of_int]\nenabled = true",
    )
    .unwrap();
}

#[cfg(feature = "builtin-convert")]
#[test]
fn numeric_facades_check_math_at_the_reference() {
    for (module, member) in [
        ("Int", "abs"),
        ("Float", "abs"),
        ("Float", "ceil"),
        ("Float", "floor"),
        ("Float", "sqrt"),
    ] {
        let import = format!("import Std.{module}\n");
        let qualified = format!("{module}.{member}");
        for prefix in ["", &import] {
            for (source, reference) in [
                (
                    format!("{prefix}{import}val f = {qualified}"),
                    qualified.as_str(),
                ),
                (format!("{prefix}import Std.{module} ({member})"), member),
            ] {
                let result = compile_thin_program(common::parse(&source));
                if cfg!(feature = "builtin-math") {
                    result.unwrap();
                } else {
                    let Err(hiko_compile::compiler::CompileError::Type(error)) = result else {
                        panic!("expected a feature error: {source}")
                    };
                    assert!(error.message.contains("builtin-math"), "{error:?}");
                    let start = source.rfind(reference).unwrap();
                    assert_eq!(error.span.start as usize, start);
                    assert_eq!(error.span.end as usize, start + reference.len());
                }
            }
        }
    }
}

#[test]
fn string_and_format_import_requirements() {
    for (module, feature) in [
        ("String", "builtin-string"),
        (
            "Format",
            if cfg!(feature = "builtin-convert") {
                "builtin-string"
            } else {
                "builtin-convert"
            },
        ),
    ] {
        let source = format!("import Std.{module}\nval x = 1");
        if cfg!(feature = "builtin-string")
            && (module == "String" || cfg!(feature = "builtin-convert"))
        {
            run_thin_source(&source, "").unwrap();
        } else {
            let error = compile_thin_source(&source).unwrap_err();
            assert!(
                error.contains("not available in this build") && error.contains(feature),
                "{error}"
            );
        }
    }
}

#[test]
fn thin_modules_report_missing_cargo_features() {
    for (module, feature, enabled) in [
        ("Int", "builtin-convert", cfg!(feature = "builtin-convert")),
        (
            "Float",
            "builtin-convert",
            cfg!(feature = "builtin-convert"),
        ),
        ("Char", "builtin-convert", cfg!(feature = "builtin-convert")),
        ("Word", "builtin-convert", cfg!(feature = "builtin-convert")),
        ("Path", "builtin-path", cfg!(feature = "builtin-path")),
    ] {
        if !enabled {
            let error =
                compile_thin_source(&format!("import Std.{module}\nval x = 1")).unwrap_err();
            assert!(
                error.contains("not available in this build") && error.contains(feature),
                "{error}"
            );
        }
    }
    if !cfg!(feature = "builtin-system") || !cfg!(feature = "builtin-testing") {
        let missing = if !cfg!(feature = "builtin-system") {
            "builtin-system"
        } else {
            "builtin-testing"
        };
        let error = compile_thin_source("import Std.System\nval x = 1").unwrap_err();
        assert!(
            error.contains("not available in this build") && error.contains(missing),
            "{error}"
        );
    }
}
