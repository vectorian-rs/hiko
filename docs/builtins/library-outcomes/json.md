# json outcome matrix

**Proposal, not implemented.** See [scope and notation](index.md),
[rules](rules.md), [native boundaries](boundaries.md) and [checks](checks.md).
Baseline: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`.

## Std.Json

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Json.json`](../../../libraries/Std-v0.1.0/modules/Json.hml#L5) (type) | `type json = BuiltinJson.json` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinJson.json` |
| [`Json.JNull`](../../../libraries/Std-v0.1.0/modules/Json.hml#L6) (value) | `BuiltinJson.json` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinJson.JNull` |
| [`Json.JBool`](../../../libraries/Std-v0.1.0/modules/Json.hml#L7) (value) | `bool -> BuiltinJson.json` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinJson.JBool` |
| [`Json.JInt`](../../../libraries/Std-v0.1.0/modules/Json.hml#L8) (value) | `int -> BuiltinJson.json` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinJson.JInt` |
| [`Json.JFloat`](../../../libraries/Std-v0.1.0/modules/Json.hml#L9) (value) | `float -> BuiltinJson.json` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinJson.JFloat` |
| [`Json.JStr`](../../../libraries/Std-v0.1.0/modules/Json.hml#L10) (value) | `string -> BuiltinJson.json` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinJson.JStr` |
| [`Json.JArray`](../../../libraries/Std-v0.1.0/modules/Json.hml#L11) (value) | `BuiltinJson.json list -> BuiltinJson.json` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinJson.JArray` |
| [`Json.JObject`](../../../libraries/Std-v0.1.0/modules/Json.hml#L12) (value) | `(string * BuiltinJson.json) list -> BuiltinJson.json` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinJson.JObject` |
| [`Json.parse`](../../../libraries/Std-v0.1.0/modules/Json.hml#L15) (function) | `string -> BuiltinJson.json` | `string -> R<Json.json, Json.error>` | [json-parse](rules-effects.md#json-parse) / [J](checks.md#j) | `BuiltinJson.parse` |
| [`Json.to_string`](../../../libraries/Std-v0.1.0/modules/Json.hml#L18) (function) | `BuiltinJson.json -> string` | `Json.json -> R<string, Json.error>` | [json-write](rules-effects.md#json-write) / [J](checks.md#j) | `BuiltinJson.to_string` |
| [`Json.get`](../../../libraries/Std-v0.1.0/modules/Json.hml#L20) (function) | `string -> string -> string` | `Json.path_part list -> Json.json -> R<O<Json.json>, Json.error>` | [json-get](rules-effects.md#json-get) / [J](checks.md#j) | `BuiltinJson.get` |
| [`Json.keys`](../../../libraries/Std-v0.1.0/modules/Json.hml#L22) (function) | `string -> string list` | `Json.json -> R<string list, Json.error>` | [json-keys](rules-effects.md#json-keys) / [J](checks.md#j) | `BuiltinJson.keys` |
| [`Json.length`](../../../libraries/Std-v0.1.0/modules/Json.hml#L24) (function) | `string -> int` | `Json.json -> R<int, Json.error>` | [json-length](rules-effects.md#json-length) / [J](checks.md#j) | `BuiltinJson.length` |

## Std.JsonReader

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`JsonReader.reader`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L8) (type) | `type reader = BuiltinJsonReader.reader` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinJsonReader.reader` |
| [`JsonReader.of_string`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L10) (function) | `string -> BuiltinJsonReader.reader` | `string -> JsonReader.reader` | [reader-start](rules-effects.md#reader-start) / [J](checks.md#j) | `BuiltinJsonReader.of_string` |
| [`JsonReader.kind`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L11) (function) | `BuiltinJsonReader.reader -> string` | `JsonReader.reader -> R<string, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.kind` |
| [`JsonReader.begin_object`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L12) (function) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.begin_object` |
| [`JsonReader.begin_array`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L13) (function) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.begin_array` |
| [`JsonReader.next_field`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L14) (function) | `BuiltinJsonReader.reader -> string Option.option` | `JsonReader.reader -> R<string Option.option, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.next_field` |
| [`JsonReader.find_next_field`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L16) (function) | `string -> BuiltinJsonReader.reader -> bool` | `string -> JsonReader.reader -> R<bool, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.find_next_field` |
| [`JsonReader.next_item`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L17) (function) | `BuiltinJsonReader.reader -> bool` | `JsonReader.reader -> R<bool, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.next_item` |
| [`JsonReader.read_null`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L18) (function) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_null` |
| [`JsonReader.read_bool`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L19) (function) | `BuiltinJsonReader.reader -> bool` | `JsonReader.reader -> R<bool, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_bool` |
| [`JsonReader.read_string`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L20) (function) | `BuiltinJsonReader.reader -> string` | `JsonReader.reader -> R<string, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_string` |
| [`JsonReader.read_number_text`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L21) (function) | `BuiltinJsonReader.reader -> string` | `JsonReader.reader -> R<string, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_number_text` |
| [`JsonReader.read_int`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L22) (function) | `BuiltinJsonReader.reader -> int` | `JsonReader.reader -> R<int, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_int` |
| [`JsonReader.read_word`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L23) (function) | `BuiltinJsonReader.reader -> word` | `JsonReader.reader -> R<word, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_word` |
| [`JsonReader.read_float`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L24) (function) | `BuiltinJsonReader.reader -> float` | `JsonReader.reader -> R<float, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_float` |
| [`JsonReader.skip`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L25) (function) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.skip` |
| [`JsonReader.finish_object`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L26) (function) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.finish_object` |
| [`JsonReader.finish_array`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L27) (function) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.finish_array` |
| [`JsonReader.finish`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L28) (function) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.finish` |
| [`JsonReader.close`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L29) (function) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> unit` | [reader-close](rules-effects.md#reader-close) / [J](checks.md#j) | `BuiltinJsonReader.close` |
| [`JsonReader.read_json_text`](../../../libraries/Std-v0.1.0/modules/JsonReader.hml#L34) (function) | `BuiltinJsonReader.reader -> string` | `JsonReader.reader -> R<string, JsonReader.error>` | [reader](rules-effects.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_json_text` |
