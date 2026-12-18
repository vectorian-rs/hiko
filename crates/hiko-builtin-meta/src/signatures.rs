#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinTypeSignature {
    /// Type variables quantified by this signature, written without the leading quote.
    pub vars: &'static [&'static str],
    /// Hiko type expression for the builtin value.
    pub ty: &'static str,
}

/// Signature quantified over the single type variable `'a`.
fn poly_a(ty: &'static str) -> Option<BuiltinTypeSignature> {
    Some(BuiltinTypeSignature { vars: &["a"], ty })
}

pub fn builtin_type_signature(name: &str) -> Option<BuiltinTypeSignature> {
    let ty = match name {
        "dict_empty" => return poly_a("'a list -> 'a BuiltinDict.t"),
        "dict_get" => return poly_a("string * 'a BuiltinDict.t -> 'a Option.option"),
        "dict_insert" => return poly_a("string * 'a * 'a BuiltinDict.t -> 'a BuiltinDict.t"),
        "dict_remove" => return poly_a("string * 'a BuiltinDict.t -> 'a BuiltinDict.t"),
        "dict_size" => return poly_a("'a BuiltinDict.t -> natural"),
        "dict_to_list" => return poly_a("'a BuiltinDict.t -> (string * 'a) list"),
        // I/O
        "print" | "println" | "eprint" | "eprintln" => {
            "string -> (unit, Stdio.error) Result.result"
        }
        "read_line" => "unit -> (string Option.option, Stdio.error) Result.result",
        "read_stdin" => "unit -> (string, Stdio.error) Result.result",

        // Representation bridges, independent of builtin-convert.
        "natural_of_int" => "int -> natural",
        "positive_of_int" => "int -> positive",
        "natural_to_int" => "natural -> int",
        "positive_to_natural" => "positive -> natural",

        // Conversions
        "int_to_string" => "int -> string",
        "float_to_string" => "float -> string",
        "string_to_int" => "string -> (int, Int.error) Result.result",
        "char_to_int" => "char -> int",
        "int_to_char" => "int -> (char, Char.error) Result.result",
        "int_to_float" => "int -> float",
        "word_to_int" => "word -> (int, Word.error) Result.result",
        "int_to_word" => "int -> (word, Word.error) Result.result",
        "word_to_string" => "word -> string",
        "string_to_word" => "string -> (word, Word.error) Result.result",

        // Width-specific numeric builtins use the current Option A ABI:
        // packed values are represented by the host primitive type at runtime.
        "numeric_int32_min_value" | "numeric_int32_max_value" => "unit -> int",
        "numeric_int32_to_int" => "int -> int",
        "numeric_int32_of_int" | "numeric_int32_neg" => {
            "int -> (int, Int32Error.error) Result.result"
        }
        "numeric_int32_wrapping_add" | "numeric_int32_saturating_add" => "int * int -> int",
        "numeric_int32_add" | "numeric_int32_sub" | "numeric_int32_mul" | "numeric_int32_div"
        | "numeric_int32_rem" => "int * int -> (int, Int32Error.error) Result.result",
        "numeric_word32_min_value" | "numeric_word32_max_value" => "unit -> word",
        "numeric_word32_of_word" => "word -> (word, Word32Error.error) Result.result",
        "numeric_word32_to_word" => "word -> word",
        "numeric_word32_of_int" => "int -> (word, Word32Error.error) Result.result",
        "numeric_word32_to_int" => "word -> int",
        "numeric_word32_saturating_add" => "word * word -> word",
        "numeric_word32_add" | "numeric_word32_sub" | "numeric_word32_mul"
        | "numeric_word32_div" | "numeric_word32_rem" => {
            "word * word -> (word, Word32Error.error) Result.result"
        }
        "numeric_float32_of_float" | "numeric_float32_to_float" | "numeric_float32_neg" => {
            "float -> float"
        }
        "numeric_float32_add"
        | "numeric_float32_sub"
        | "numeric_float32_mul"
        | "numeric_float32_div" => "float * float -> float",

        // String
        "string_length" => "string -> natural",
        "string_byte_length" => "string -> natural",
        "substring" => "string * natural * natural -> (string, String.error) Result.result",
        "string_contains" | "starts_with" | "ends_with" => "string * string -> bool",
        "trim" | "to_upper" | "to_lower" => "string -> string",
        "split" => "string * string -> string list",
        "string_replace" => "string * string * string -> string",
        "string_join" => "string list * string -> string",

        // Math
        "sqrt" | "abs_float" => "float -> float",
        "abs_int" => "int -> (int, Int.error) Result.result",
        "floor" | "ceil" => "float -> (int, Float.error) Result.result",

        // Filesystem and path
        "read_file" => "string -> (string, Filesystem.error) Result.result",
        "read_file_bytes" => "string -> (bytes, Filesystem.error) Result.result",
        "write_file" => "string * string -> (unit, Filesystem.error) Result.result",
        "file_exists" | "is_dir" | "is_file" => "string -> (bool, Filesystem.error) Result.result",
        "list_dir" | "glob" | "walk_dir" => {
            "string -> (string list, Filesystem.error) Result.result"
        }
        "remove_file" | "create_dir" => "string -> (unit, Filesystem.error) Result.result",
        "path_join" => "string * string -> string",

        // HTTP
        "http_header_bytes" => "string * (string * bytes) list -> bytes list",
        "http_header_text" => {
            "string * (string * bytes) list -> (string list, Client.error) Result.result"
        }
        "http_get" => {
            "string -> (int * (string * bytes) list * string, Client.error) Result.result"
        }
        "http" => {
            "string * string * (string * string) list * string -> (int * (string * bytes) list * string, Client.error) Result.result"
        }
        "http_bytes" => {
            "string * string * (string * string) list * string -> (int * (string * bytes) list * bytes, Client.error) Result.result"
        }
        "http_json" | "http_msgpack" => {
            "string * string * (string * string) list * string -> (int * (string * bytes) list * BuiltinJson.json, Client.error) Result.result"
        }

        // Bytes, hash, random
        "bytes_length" => "bytes -> natural",
        "bytes_to_string" => "bytes -> (string, Bytes.error) Result.result",
        "string_to_bytes" => "string -> bytes",
        "bytes_get" => "bytes * natural -> int Option.option",
        "bytes_slice" => "bytes * natural * natural -> (bytes, Bytes.error) Result.result",
        "blake3" => "bytes -> string",
        "random_bytes" => "natural -> (bytes, RandomError.error) Result.result",
        "rng_seed" => "bytes -> rng",
        "rng_bytes" => "rng * natural -> bytes * rng",
        "rng_int" => "rng * positive -> natural * rng",

        // Regex and JSON
        "regex_match" => "string * string -> (bool, Regex.error) Result.result",
        "regex_replace" => "string * string * string -> (string, Regex.error) Result.result",
        "json_get" => {
            "BuiltinJson.json * Json.path_part list -> (BuiltinJson.json Option.option, Json.error) Result.result"
        }
        "json_keys" => "BuiltinJson.json -> (string list, Json.error) Result.result",
        "json_length" => "BuiltinJson.json -> (natural, Json.error) Result.result",
        "json_parse" => "string -> (BuiltinJson.json, Json.error) Result.result",
        "json_to_string" => "BuiltinJson.json -> (string, Json.error) Result.result",
        "json_reader_of_string" => "string -> BuiltinJsonReader.reader",
        "json_reader_kind"
        | "json_reader_read_string"
        | "json_reader_read_number_text"
        | "json_reader_read_json_text" => {
            "BuiltinJsonReader.reader -> (string, JsonReader.error) Result.result"
        }
        "json_reader_begin_object"
        | "json_reader_begin_array"
        | "json_reader_read_null"
        | "json_reader_skip"
        | "json_reader_finish_object"
        | "json_reader_finish_array"
        | "json_reader_finish" => {
            "BuiltinJsonReader.reader -> (unit, JsonReader.error) Result.result"
        }
        "json_reader_close" => "BuiltinJsonReader.reader -> unit",
        "json_reader_next_field" => {
            "BuiltinJsonReader.reader -> (string Option.option, JsonReader.error) Result.result"
        }
        "json_reader_find_next_field" => {
            "string * BuiltinJsonReader.reader -> (bool, JsonReader.error) Result.result"
        }
        "json_reader_next_item" | "json_reader_read_bool" => {
            "BuiltinJsonReader.reader -> (bool, JsonReader.error) Result.result"
        }
        "json_reader_read_int" => {
            "BuiltinJsonReader.reader -> (int, JsonReader.error) Result.result"
        }
        "json_reader_read_word" => {
            "BuiltinJsonReader.reader -> (word, JsonReader.error) Result.result"
        }
        "json_reader_read_float" => {
            "BuiltinJsonReader.reader -> (float, JsonReader.error) Result.result"
        }

        // Environment, time, date
        "getenv" => "string -> (string Option.option, Env.error) Result.result",
        "epoch" | "monotonic_ms" => "unit -> int",
        "epoch_ms" => "unit -> (int, Time.error) Result.result",
        "sleep" => "natural -> (unit, Time.error) Result.result",
        "date_utc_tz" => "unit -> string",
        "date_local_tz" | "date_utc_now" => "unit -> (string, Date.error) Result.result",
        "date_timezone_of" | "date_now_in" | "date_to_timezone" => {
            "string -> (string, Date.error) Result.result"
        }
        "date_fixed_offset" => "int -> (string, Date.error) Result.result",
        "date_from_instant" => "int * string -> (string, Date.error) Result.result",
        "date_to_epoch_ms" => "string -> (int, Date.error) Result.result",
        "date_in_timezone" => "string * string -> (string, Date.error) Result.result",
        "date_year" | "date_month" | "date_day" | "date_hour" | "date_minute" | "date_second"
        | "date_millisecond" | "date_weekday" => "string -> int",
        "date_to_rfc3339" | "date_to_rfc2822" | "date_parse_rfc3339" | "date_parse_rfc9557" => {
            "string -> (string, Date.error) Result.result"
        }
        "date_format" => "string * string -> (string, Date.error) Result.result",

        // Process
        "spawn" => return poly_a("(unit -> 'a) -> 'a pid"),
        "await_process" => return poly_a("'a pid -> 'a"),
        "await_process_result" => return poly_a("'a pid -> 'a BuiltinFiber.await_result"),
        "fiber_await_all" => return poly_a("'a pid list -> 'a list BuiltinFiber.await_result"),
        "cancel" => return poly_a("'a pid -> unit"),
        "wait_any" => return poly_a("'a pid list -> 'a pid"),

        // Exec, system, testing
        "exec" => {
            "string * string list -> (Exec.status * string * string, Exec.error) Result.result"
        }
        "exit" => "int -> unit",
        "assert" => "bool * string -> unit",
        "panic" => return poly_a("string -> 'a"),
        "assert_eq" => return poly_a("'a * 'a * string -> unit"),
        _ => return None,
    };
    Some(BuiltinTypeSignature { vars: &[], ty })
}

pub fn builtin_type_signatures() -> impl Iterator<Item = (&'static str, BuiltinTypeSignature)> {
    crate::builtins()
        .filter_map(|meta| builtin_type_signature(meta.name).map(|sig| (meta.name, sig)))
}

pub const PROCESS_AWAIT_RESULT_CONSTRUCTORS: &[(&str, u16, usize)] = &[("Ok", 0, 1), ("Err", 1, 1)];
pub const PROCESS_JOIN_ERROR_CONSTRUCTORS: &[(&str, u16, usize)] = &[
    ("RuntimeError", 0, 1),
    ("Cancelled", 1, 0),
    ("FuelExhausted", 2, 0),
    ("AlreadyJoined", 3, 0),
    ("HeapObjectLimitExceeded", 4, 1),
];

pub const PROCESS_AWAIT_RESULT_OK_TAG: u16 = PROCESS_AWAIT_RESULT_CONSTRUCTORS[0].1;
pub const PROCESS_AWAIT_RESULT_ERR_TAG: u16 = PROCESS_AWAIT_RESULT_CONSTRUCTORS[1].1;
pub const PROCESS_JOIN_ERROR_RUNTIME_ERROR_TAG: u16 = PROCESS_JOIN_ERROR_CONSTRUCTORS[0].1;
pub const PROCESS_JOIN_ERROR_CANCELLED_TAG: u16 = PROCESS_JOIN_ERROR_CONSTRUCTORS[1].1;
pub const PROCESS_JOIN_ERROR_FUEL_EXHAUSTED_TAG: u16 = PROCESS_JOIN_ERROR_CONSTRUCTORS[2].1;
pub const PROCESS_JOIN_ERROR_ALREADY_JOINED_TAG: u16 = PROCESS_JOIN_ERROR_CONSTRUCTORS[3].1;
pub const PROCESS_JOIN_ERROR_HEAP_LIMIT_TAG: u16 = PROCESS_JOIN_ERROR_CONSTRUCTORS[4].1;

#[cfg(test)]
mod tests {
    #[test]
    fn every_enabled_builtin_has_a_type_signature() {
        let missing: Vec<_> = crate::builtins()
            .filter(|meta| super::builtin_type_signature(meta.name).is_none())
            .map(|meta| meta.name)
            .collect();
        assert!(
            missing.is_empty(),
            "missing builtin signatures: {missing:?}"
        );
    }

    #[test]
    fn returning_native_results_only_use_supplied_type_variables() {
        // panic never returns. This exception is limited to the compiler's
        // own builtin table, not a name an extension can choose.
        let mut invalid = Vec::new();
        for meta in crate::ALL_FAMILIES.iter().flat_map(|(_, family)| *family) {
            let signature = super::builtin_type_signature(meta.name)
                .unwrap_or_else(|| panic!("missing signature for {}", meta.name));
            let ty = crate::NativeType::parse(signature.ty).unwrap();
            let domain = ty.result_domain();
            assert_eq!(
                domain.is_err(),
                crate::nested_result_guard(meta.name),
                "{}",
                meta.name
            );
            assert_eq!(
                domain.ok().flatten(),
                crate::builtin_result_domain(meta.name),
                "{}",
                meta.name
            );
            if meta.name != "panic"
                && let Err(err) = ty.check_result_variables(crate::NativeHost::Builtin)
            {
                invalid.push((meta.name, err));
            }
        }
        assert!(
            invalid.is_empty(),
            "invalid native result variables: {invalid:?}"
        );
    }
}
