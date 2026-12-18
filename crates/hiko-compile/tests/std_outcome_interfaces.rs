//! #280 A1: the pinned facades must expose canonical, module-owned outcomes.
#![cfg(feature = "loader-integrity-blake3")]

use hiko_compile::compiler::{Compiler, ModuleLoaderOptions};
use hiko_syntax::{lexer::Lexer, parser::Parser};
use std::path::Path;

fn check(source: &str) -> Result<(), String> {
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let program = Parser::new(Lexer::new(source, 0).tokenize().unwrap())
        .parse_program()
        .unwrap();
    Compiler::compile_file_with_options(
        program,
        &crate_root.join("std_outcome_interfaces.hml"),
        ModuleLoaderOptions {
            local_package_root: Some(crate_root.join("../../libraries")),
            cache_dir: Some(
                std::env::temp_dir().join(format!("hiko-std-outcomes-{}", std::process::id())),
            ),
            ..Default::default()
        },
    )
    .map(|_| ())
    .map_err(|error| format!("{error:?}"))
}

#[cfg(feature = "builtin-default")]
#[test]
fn facade_signatures_use_the_owning_errors() {
    check(r#"
import Std.Result (type Result)
import Std.Option (type Option)
import Std.Int
import Std.Int32
import Std.Word
import Std.Word32
import Std.Float
import Std.Bytes
import Std.Char
import Std.String
import Std.Format
import Std.Env
import Std.Random
import Std.Time
import Std.Stdio
import Std.Exec
import Std.Fiber
import Std.Log
import Sre.Health
import Sre.Report
import Http.Client
val _ : String -> Result(Int, Int.Error) = Int.of_string
val _ : Int -> Result(Int, Int.Error) = Int.abs
val _ : Int -> Result(Char, Char.Error) = Char.of_int
val _ : String -> Result(Word, Word.Error) = Word.of_string
val _ : Int -> Result(Word, Word.Error) = Word.of_int
val _ : Word -> Result(Int, Word.Error) = Word.to_int
val _ : Float -> Result(Int, Float.Error) = Float.ceil
val _ : Float -> Result(Int, Float.Error) = Float.floor
val _ : List(Float -> Float) = [Float.abs, Float.sqrt]
val _ : Int -> Float = Float.of_int
val _ : Bytes -> Random.T = Random.seed
val _ : List(Natural -> String -> String) = [Format.clip, Format.column, Format.pad_left, Format.pad_right]
val _ : Unit -> Time.Monotonic = Time.monotonic_now
val _ : Int -> Time.Instant = Time.of_epoch_ms
val _ : Time.Instant -> Int = Time.to_epoch_ms
val _ : List(Time.Duration -> Natural) = [Time.to_ms, Time.to_s]
val _ : Fiber.Error -> String = Fiber.render_error
val _ : Fiber.ChildError -> Fiber.Error = Fiber.Child
val _ : String -> Fiber.ChildError = Fiber.RuntimeError
val _ : Natural * Natural -> Fiber.ChildError = Fiber.HeapObjectLimitExceeded
val _ : List(Fiber.ChildError) = [Fiber.Cancelled, Fiber.AlreadyJoined, Fiber.FuelExhausted]
val _ : Int32.T -> Int32.T -> Int32.T = Int32.wrapping_add
val _ : Word32.T -> Word32.T -> Word32.T = Word32.saturating_add
val _ : Int -> Result(Int32.T, Int32Error.Error) = Int32.of_int
val _ : Int -> Result(Word32.T, Word32Error.Error) = Word32.of_int
val _ : Word -> Result(Word32.T, Word32Error.Error) = Word32.of_word
val _ : Int32.T -> Result(Int32.T, Int32Error.Error) = Int32.neg
val _ : List(Int32.T -> Int32.T -> Result(Int32.T, Int32Error.Error)) = [Int32.add, Int32.sub, Int32.mul, Int32.div, Int32.rem]
val _ : List(Word32.T -> Word32.T -> Result(Word32.T, Word32Error.Error)) = [Word32.add, Word32.sub, Word32.mul, Word32.div, Word32.rem]
val _ : Bytes -> Result(String, Bytes.Error) = Bytes.to_string
val _ : Natural -> Bytes -> Option(Int) = Bytes.get
val _ : Natural -> Natural -> Bytes -> Result(Bytes, Bytes.Error) = Bytes.slice
val _ : Natural -> Natural -> String -> Result(String, String.Error) = String.substring
val _ : String -> List(Format.FmtItem) -> Result(String, Format.Error) = Format.format
val _ : List(Natural) -> List(String) -> Result(List(String), Format.Error) = Format.row_with_widths
val _ : String -> Result(Option(String), Env.Error) = Env.get
val _ : Natural -> Result(Bytes, RandomError.Error) = Random.entropy
val _ : Natural -> Random.T -> Bytes * Random.T = Random.bytes
val _ : Positive -> Random.T -> Natural * Random.T = Random.int_between
val _ : Unit -> Result(Time.Instant, Time.Error) = Time.now
val _ : Natural -> Time.Duration = Time.from_ms
val _ : Natural -> Result(Time.Duration, Time.Error) = Time.from_s
val _ : Time.Instant * Time.Instant -> Result(Option(Time.Duration), Time.Error) = Time.diff
val _ : Time.Monotonic * Time.Monotonic -> Result(Option(Time.Duration), Time.Error) = Time.elapsed
val _ : Time.Duration * Time.Duration -> Result(Option(Time.Duration), Time.Error) = Time.sub_duration
val _ : Time.Duration * Time.Duration -> Result(Time.Duration, Time.Error) = Time.add_duration
val _ : Time.Instant * Time.Duration -> Result(Time.Instant, Time.Error) = Time.shift
val _ : Time.Duration -> Result(Unit, Time.Error) = Time.sleep
val _ : List(String -> Result(Unit, Stdio.Error)) = [Stdio.print, Stdio.println, Stdio.eprint, Stdio.eprintln]
val _ : Unit -> Result(Option(String), Stdio.Error) = Stdio.read_line
val _ : Unit -> Result(String, Stdio.Error) = Stdio.read_stdin
val _ : String -> List(String) -> Result(Exec.Status * String * String, Exec.Error) = Exec.run
val _ : Fiber.T(Int) -> Result(Int, Fiber.Error) = Fiber.join
val _ : List(Fiber.T(Int)) -> Result(List(Int), Fiber.Error) = Fiber.join_all
val _ : List(Unit -> Int) -> Result(List(Int), Fiber.Error) = Fiber.all
val _ : List(Unit -> Int) -> Result(Int, Fiber.Error) = Fiber.any
val _ : (Unit -> Int) * (Unit -> String) -> Result(Int * String, Fiber.Error) = Fiber.both
val _ : (Unit -> Int) * (Unit -> Int) -> Result(Int, Fiber.Error) = Fiber.first
val _ : String -> Result(Log.Level, Log.Error) = Log.parse_level
val _ : String -> Result(Option(Log.Level), Log.Error) = Log.from_env
val _ : Int * Log.Level * String * String -> Result(String, Log.Error) = Log.format_line
val _ : Log.Logger -> Log.Level -> String -> Result(Unit, Log.Error) = Log.log
val _ : Log.Level -> String -> String -> Result(Unit, Log.Error) = Log.emit
val _ : List(Log.Logger -> String -> Result(Unit, Log.Error)) = [Log.trace,Log.debug,Log.info,Log.warn,Log.error]
val _ : List(String -> String -> Result(Unit, Log.Error)) = [Log.emit_trace,Log.emit_debug,Log.emit_info,Log.emit_warn,Log.emit_error]
val _ : (String -> Result(Unit, Log.Error)) -> Log.Level -> (Unit -> Int) -> Int = Log.handle_with
val _ : List(String * List(Health.Check) -> Result(Health.Status, Report.Error)) = [Report.print,Report.print_all]
val _ : (Health.Check -> Bool) -> String * List(Health.Check) -> Result(Health.Status, Report.Error) = Report.report
val _ : String -> Client.Headers -> List(Bytes) = Client.header_bytes
val _ : String -> Client.Headers -> Result(List(String), Client.Error) = Client.header_text
val _ : String -> Result(Int * Client.Headers * String, Client.Error) = Client.get
type Request = String * String * List(String * String) * String
val _ : Request -> Result(Int * Client.Headers * String, Client.Error) = Client.request
val _ : Request -> Result(Int * Client.Headers * Bytes, Client.Error) = Client.request_bytes
val _ : List(Request -> Result(Int * Client.Headers * Client.Json, Client.Error)) = [Client.request_json, Client.request_msgpack]
"#).unwrap();
}

#[cfg(feature = "builtin-all")]
#[test]
fn optional_facade_signatures_use_the_owning_errors() {
    check(r#"
import Std.Result (type Result)
import Std.Option (type Option)
import Std.Date
import Std.Time
import Std.Regex
import Std.Json
import Std.JsonReader
val _ : String -> String -> Result(Bool, Regex.Error) = Regex.matches
val _ : String -> String -> String -> Result(String, Regex.Error) = Regex.replace
val _ : Unit -> Result(Date.Timezone, Date.Error) = Date.local_timezone
val _ : String -> Result(Date.Timezone, Date.Error) = Date.timezone_of
val _ : Int -> Result(Date.Timezone, Date.Error) = Date.fixed_offset
val _ : Unit -> Result(Date.Date, Date.Error) = Date.utc_now
val _ : Date.Timezone -> Result(Date.Date, Date.Error) = Date.now_in
val _ : Time.Instant * Date.Timezone -> Result(Date.Date, Date.Error) = Date.from_instant
val _ : Date.Date -> Result(Time.Instant, Date.Error) = Date.to_instant
val _ : Date.Date -> Result(Date.Timezone, Date.Error) = Date.to_timezone
val _ : Date.Date * Date.Timezone -> Result(Date.Date, Date.Error) = Date.in_timezone
val _ : Date.Timezone = Date.utc
val _ : Date.Timezone -> String = Date.timezone_name
val _ : List(Date.Date -> Int) = [Date.year, Date.month, Date.day, Date.hour, Date.minute, Date.second, Date.millisecond, Date.weekday]
val _ : Date.Date -> String = Date.to_rfc9557
val _ : List(Date.Date -> Result(String, Date.Error)) = [Date.to_rfc3339, Date.to_rfc2822]
val _ : String * Date.Date -> Result(String, Date.Error) = Date.format
val _ : List(String -> Result(Date.Date, Date.Error)) = [Date.parse_rfc3339, Date.parse_rfc9557]
val _ : String -> Result(Json.Json, Json.Error) = Json.parse
val _ : Json.Json -> Result(String, Json.Error) = Json.to_string
val _ : List(Json.PathPart) -> Json.Json -> Result(Option(Json.Json), Json.Error) = Json.get
val _ : Json.Json -> Result(List(String), Json.Error) = Json.keys
val _ : Json.Json -> Result(Natural, Json.Error) = Json.length
type Reader = JsonReader.Reader
val _ : String -> Reader = JsonReader.of_string
val _ : Reader -> Unit = JsonReader.close
val _ : List(Reader -> Result(String, JsonReader.Error)) = [JsonReader.kind,JsonReader.read_string,JsonReader.read_json_text,JsonReader.read_number_text]
val _ : List(Reader -> Result(Unit, JsonReader.Error)) = [JsonReader.begin_object,JsonReader.begin_array,JsonReader.read_null,JsonReader.skip,JsonReader.finish_object,JsonReader.finish_array,JsonReader.finish]
val _ : Reader -> Result(Option(String), JsonReader.Error) = JsonReader.next_field
val _ : String -> Reader -> Result(Bool, JsonReader.Error) = JsonReader.find_next_field
val _ : List(Reader -> Result(Bool, JsonReader.Error)) = [JsonReader.next_item,JsonReader.read_bool]
val _ : Reader -> Result(Int, JsonReader.Error) = JsonReader.read_int
val _ : Reader -> Result(Word, JsonReader.Error) = JsonReader.read_word
val _ : Reader -> Result(Float, JsonReader.Error) = JsonReader.read_float
"#).unwrap();
}

/// The type the compiler infers for `expr`, read from its mismatch with `Unit`.
#[cfg(feature = "builtin-filesystem")]
fn type_of(imports: &str, expr: &str) -> String {
    let error = check(&format!("{imports}\nval _ : Unit = {expr}")).unwrap_err();
    error
        .split_once("expected ")
        .and_then(|(_, rest)| rest.split_once(", found Unit"))
        .map_or(error.clone(), |(ty, _)| ty.to_string())
}

#[cfg(feature = "builtin-filesystem")]
#[test]
fn changed_filesystem_exports_have_canonical_types() {
    for (expr, ty) in [
        (
            "Filesystem.read_text",
            "String -> Result.Result(String, Filesystem.Error)",
        ),
        (
            "Filesystem.read_bytes",
            "String -> Result.Result(Bytes, Filesystem.Error)",
        ),
        (
            "Filesystem.write_text",
            "String -> String -> Result.Result(Unit, Filesystem.Error)",
        ),
        (
            "Filesystem.exists",
            "String -> Result.Result(Bool, Filesystem.Error)",
        ),
        (
            "Filesystem.is_directory",
            "String -> Result.Result(Bool, Filesystem.Error)",
        ),
        (
            "Filesystem.is_regular_file",
            "String -> Result.Result(Bool, Filesystem.Error)",
        ),
        (
            "Filesystem.remove",
            "String -> Result.Result(Unit, Filesystem.Error)",
        ),
        (
            "Filesystem.create_directory",
            "String -> Result.Result(Unit, Filesystem.Error)",
        ),
        (
            "Filesystem.list_entries",
            "String -> Result.Result(List(String), Filesystem.Error)",
        ),
        (
            "Filesystem.glob_matches",
            "String -> Result.Result(List(String), Filesystem.Error)",
        ),
        (
            "Filesystem.walk",
            "String -> Result.Result(List(String), Filesystem.Error)",
        ),
        ("Filesystem.InvalidPattern", "Filesystem.Error"),
        ("Filesystem.InvalidPathEncoding", "Filesystem.Error"),
        ("Filesystem.NotFound", "Filesystem.IoKind"),
        ("Filesystem.Io", "Filesystem.IoKind -> Filesystem.Error"),
        ("Filesystem.PermissionDenied", "Filesystem.IoKind"),
        ("Filesystem.InvalidUtf8", "Natural -> Filesystem.Error"),
    ] {
        assert_eq!(type_of("import Std.Filesystem", expr), ty, "{expr}");
    }
    // The canonical annotations compile, with qualified and selective imports.
    check(
        "import Std.Filesystem\nimport Std.Result (type Result)\n\
         val read : String -> Result(String, Filesystem.Error) = Filesystem.read_text",
    )
    .unwrap();
    check("import Std.Filesystem (type Error, Io, NotFound)\nval e : Error = Io NotFound").unwrap();
    // The old type no longer fits.
    let error = check("import Std.Filesystem\nval read : String -> String = Filesystem.read_text")
        .unwrap_err();
    assert!(error.contains("type mismatch"), "{error}");
}

#[cfg(feature = "builtin-filesystem")]
#[test]
fn lookalikes_and_raw_calls_get_no_native_identity() {
    for source in [
        // An importer's own Error is a different type.
        "import Std.Filesystem\n\
         datatype Error = NotFound | PermissionDenied | InvalidUtf8 of Int\n\
         val e : Error = Filesystem.Io Filesystem.NotFound",
        // So is an importer's own Result.
        "import Std.Filesystem\n\
         datatype R(a, e) = Ok of a | Err of e\n\
         val r : R(String, Filesystem.Error) = Filesystem.run (fn () => Filesystem.read_text \"x\")",
    ] {
        let error = check(source).unwrap_err();
        assert!(error.contains("type mismatch"), "{source}: {error}");
    }
    // The raw builtin is internal to its owner.
    let error = check("val r = read_file \"x\"").unwrap_err();
    assert!(error.contains("internal"), "{error}");
}

#[test]
fn missing_features_are_reported_by_the_owning_facade() {
    for (module, feature, enabled) in [
        (
            "Std.Filesystem",
            "builtin-filesystem",
            cfg!(feature = "builtin-filesystem"),
        ),
        (
            "Http.Client",
            "builtin-http",
            cfg!(feature = "builtin-http"),
        ),
        ("Std.Json", "builtin-json", cfg!(feature = "builtin-json")),
        (
            "Std.JsonReader",
            "builtin-json-reader",
            cfg!(feature = "builtin-json-reader"),
        ),
        (
            "Std.Regex",
            "builtin-regex",
            cfg!(feature = "builtin-regex"),
        ),
        ("Std.Exec", "builtin-exec", cfg!(feature = "builtin-exec")),
        ("Std.Time", "builtin-time", cfg!(feature = "builtin-time")),
        #[cfg(feature = "builtin-time")]
        ("Std.Date", "builtin-date", cfg!(feature = "builtin-date")),
    ] {
        if !enabled {
            let error = check(&format!("import {module}")).unwrap_err();
            assert!(
                error.contains(&format!("enable cargo feature '{feature}'")),
                "{module}: {error}"
            );
        }
    }
}
