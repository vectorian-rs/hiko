# format / log outcome matrix

**Proposal, not implemented.** See [scope and notation](index.md),
[rules](rules.md), [native boundaries](boundaries.md) and [checks](checks.md).
Baseline: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`.

## Std.Format

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Format.fmt_item`](../../../libraries/Std-v0.1.0/modules/Format.hml#L5) (datatype) | `datatype fmt_item = INT of int \| BOOL of bool \| STR of string \| REAL of float` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Format.INT`](../../../libraries/Std-v0.1.0/modules/Format.hml#L6) (constructor) | `int -> Format.fmt_item` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Format.BOOL`](../../../libraries/Std-v0.1.0/modules/Format.hml#L7) (constructor) | `bool -> Format.fmt_item` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Format.STR`](../../../libraries/Std-v0.1.0/modules/Format.hml#L8) (constructor) | `string -> Format.fmt_item` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Format.REAL`](../../../libraries/Std-v0.1.0/modules/Format.hml#L9) (constructor) | `float -> Format.fmt_item` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Format.bool_to_string`](../../../libraries/Std-v0.1.0/modules/Format.hml#L11) (function) | `bool -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Format.item_to_string`](../../../libraries/Std-v0.1.0/modules/Format.hml#L13) (function) | `string -> Format.fmt_item -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinFloat.to_string`, `BuiltinInt.to_string` |
| [`Format.format_loop`](../../../libraries/Std-v0.1.0/modules/Format.hml#L21) (function) | `string -> int -> int -> Format.fmt_item list -> string -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinString.substring` |
| [`Format.format`](../../../libraries/Std-v0.1.0/modules/Format.hml#L38) (function) | `string -> Format.fmt_item list -> string` | `string -> Format.fmt_item list -> R<string, Format.error>` | [format](rules-effects.md#format) / [V](checks.md#v) | `BuiltinString.length` |
| [`Format.spaces`](../../../libraries/Std-v0.1.0/modules/Format.hml#L40) (function) | `int -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Format.pad_right`](../../../libraries/Std-v0.1.0/modules/Format.hml#L42) (function) | `int -> string -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.length` |
| [`Format.pad_left`](../../../libraries/Std-v0.1.0/modules/Format.hml#L45) (function) | `int -> string -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.length` |
| [`Format.clip`](../../../libraries/Std-v0.1.0/modules/Format.hml#L48) (function) | `int -> string -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.length`, `BuiltinString.substring` |
| [`Format.column`](../../../libraries/Std-v0.1.0/modules/Format.hml#L53) (function) | `int -> string -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.length`, `BuiltinString.substring` |
| [`Format.row`](../../../libraries/Std-v0.1.0/modules/Format.hml#L60) (function) | `string list -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.join` |
| [`Format.lines`](../../../libraries/Std-v0.1.0/modules/Format.hml#L62) (function) | `string list -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.join` |
| [`Format.row_with_widths`](../../../libraries/Std-v0.1.0/modules/Format.hml#L64) (function) | `int list -> string list -> string list` | `int list -> string list -> R<string list, Format.error>` | [widths](rules-effects.md#widths) / [V](checks.md#v) | `BuiltinString.length`, `BuiltinString.substring` |

## Std.Log

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Log.level`](../../../libraries/Std-v0.1.0/modules/Log.hml#L26) (datatype) | `datatype level = Trace \| Debug \| Info \| Warn \| Error` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Log.Trace`](../../../libraries/Std-v0.1.0/modules/Log.hml#L26) (constructor) | `Log.level` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Log.Debug`](../../../libraries/Std-v0.1.0/modules/Log.hml#L26) (constructor) | `Log.level` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Log.Info`](../../../libraries/Std-v0.1.0/modules/Log.hml#L26) (constructor) | `Log.level` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Log.Warn`](../../../libraries/Std-v0.1.0/modules/Log.hml#L26) (constructor) | `Log.level` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Log.Error`](../../../libraries/Std-v0.1.0/modules/Log.hml#L26) (constructor) | `Log.level` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Log.severity`](../../../libraries/Std-v0.1.0/modules/Log.hml#L28) (function) | `Log.level -> int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Log.level_name`](../../../libraries/Std-v0.1.0/modules/Log.hml#L36) (function) | `Log.level -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Log.enabled`](../../../libraries/Std-v0.1.0/modules/Log.hml#L45) (function) | `Log.level * Log.level -> bool` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Log.parse_level`](../../../libraries/Std-v0.1.0/modules/Log.hml#L47) (function) | `string -> Log.level Option.option` | `string -> R<Log.level, Log.error>` | [log-level](rules-effects.md#log-level) / [H](checks.md#h) | `BuiltinString.lower`, `BuiltinString.trim` |
| [`Log.from_env`](../../../libraries/Std-v0.1.0/modules/Log.hml#L59) (function) | `string -> Log.level -> Log.level` | `string -> R<O<Log.level>, Log.error>` | [log-env](rules-effects.md#log-env) / [H](checks.md#h) | `BuiltinEnv.get` |
| [`Log.pad_right`](../../../libraries/Std-v0.1.0/modules/Log.hml#L64) (function) | `int -> string -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinString.length` |
| [`Log.two`](../../../libraries/Std-v0.1.0/modules/Log.hml#L67) (function) | `int -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinInt.to_string` |
| [`Log.concat`](../../../libraries/Std-v0.1.0/modules/Log.hml#L69) (function) | `string list -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinString.join` |
| [`Log.civil`](../../../libraries/Std-v0.1.0/modules/Log.hml#L75) (function) | `int -> int * int * int` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Log.timestamp`](../../../libraries/Std-v0.1.0/modules/Log.hml#L91) (function) | `int -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinInt.to_string` |
| [`Log.format_line`](../../../libraries/Std-v0.1.0/modules/Log.hml#L103) (function) | `int * Log.level * string * string -> string` | `int * Log.level * string * string -> R<string, Log.error>` | [log-format](rules-effects.md#log-format) / [H](checks.md#h) | — |
| [`Log.field_parts`](../../../libraries/Std-v0.1.0/modules/Log.hml#L109) (function) | `(string * string) list -> string list` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Log.kv`](../../../libraries/Std-v0.1.0/modules/Log.hml#L124) (function) | `string -> (string * string) list -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Log.now_ms`](../../../libraries/Std-v0.1.0/modules/Log.hml#L126) (function) | `unit -> int` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinTime.epoch_ms` |
| [`Log.logger`](../../../libraries/Std-v0.1.0/modules/Log.hml#L130) (datatype) | `datatype logger = Logger of level * string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Log.Logger`](../../../libraries/Std-v0.1.0/modules/Log.hml#L130) (constructor) | `Log.level * string -> Log.logger` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Log.make`](../../../libraries/Std-v0.1.0/modules/Log.hml#L133) (function) | `Log.level * string -> Log.logger` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Log.log`](../../../libraries/Std-v0.1.0/modules/Log.hml#L135) (function) | `Log.logger -> Log.level -> string -> unit` | `Log.logger -> Log.level -> string -> R<unit, Log.error>` | [log-output](rules-effects.md#log-output) / [H](checks.md#h) | `BuiltinStdio.eprintln` |
| [`Log.trace`](../../../libraries/Std-v0.1.0/modules/Log.hml#L140) (function) | `Log.logger -> string -> unit` | `Log.logger -> string -> R<unit, Log.error>` | [log-output](rules-effects.md#log-output) / [H](checks.md#h) | — |
| [`Log.debug`](../../../libraries/Std-v0.1.0/modules/Log.hml#L142) (function) | `Log.logger -> string -> unit` | `Log.logger -> string -> R<unit, Log.error>` | [log-output](rules-effects.md#log-output) / [H](checks.md#h) | — |
| [`Log.info`](../../../libraries/Std-v0.1.0/modules/Log.hml#L144) (function) | `Log.logger -> string -> unit` | `Log.logger -> string -> R<unit, Log.error>` | [log-output](rules-effects.md#log-output) / [H](checks.md#h) | — |
| [`Log.warn`](../../../libraries/Std-v0.1.0/modules/Log.hml#L146) (function) | `Log.logger -> string -> unit` | `Log.logger -> string -> R<unit, Log.error>` | [log-output](rules-effects.md#log-output) / [H](checks.md#h) | — |
| [`Log.error`](../../../libraries/Std-v0.1.0/modules/Log.hml#L148) (function) | `Log.logger -> string -> unit` | `Log.logger -> string -> R<unit, Log.error>` | [log-output](rules-effects.md#log-output) / [H](checks.md#h) | — |
| [`Log.LogEvent`](../../../libraries/Std-v0.1.0/modules/Log.hml#L152) (effect) | `effect LogEvent of level * string * string` | `level * string * string => R<unit, Log.error>` | [log-event](rules-effects.md#log-event) / [H](checks.md#h) | — |
| [`Log.emit`](../../../libraries/Std-v0.1.0/modules/Log.hml#L154) (function) | `Log.level -> string -> string -> unit` | `Log.level -> string -> string -> R<unit, Log.error>` | [log-event](rules-effects.md#log-event) / [H](checks.md#h) | — |
| [`Log.emit_trace`](../../../libraries/Std-v0.1.0/modules/Log.hml#L156) (function) | `string -> string -> unit` | `string -> string -> R<unit, Log.error>` | [log-event](rules-effects.md#log-event) / [H](checks.md#h) | — |
| [`Log.emit_debug`](../../../libraries/Std-v0.1.0/modules/Log.hml#L158) (function) | `string -> string -> unit` | `string -> string -> R<unit, Log.error>` | [log-event](rules-effects.md#log-event) / [H](checks.md#h) | — |
| [`Log.emit_info`](../../../libraries/Std-v0.1.0/modules/Log.hml#L160) (function) | `string -> string -> unit` | `string -> string -> R<unit, Log.error>` | [log-event](rules-effects.md#log-event) / [H](checks.md#h) | — |
| [`Log.emit_warn`](../../../libraries/Std-v0.1.0/modules/Log.hml#L162) (function) | `string -> string -> unit` | `string -> string -> R<unit, Log.error>` | [log-event](rules-effects.md#log-event) / [H](checks.md#h) | — |
| [`Log.emit_error`](../../../libraries/Std-v0.1.0/modules/Log.hml#L164) (function) | `string -> string -> unit` | `string -> string -> R<unit, Log.error>` | [log-event](rules-effects.md#log-event) / [H](checks.md#h) | — |
| [`Log.handle_with`](../../../libraries/Std-v0.1.0/modules/Log.hml#L167) (function) | `(string -> unit) -> Log.level -> (unit -> 'a) -> 'a` | `(string -> R<unit, Log.error>) -> Log.level -> (unit -> 'a) -> 'a` | [log-handler](rules-effects.md#log-handler) / [H](checks.md#h) | — |
| [`Log.to_stderr`](../../../libraries/Std-v0.1.0/modules/Log.hml#L182) (function) | `Log.level -> (unit -> 'a) -> 'a` | `Log.level -> (unit -> 'a) -> 'a` | [log-handler](rules-effects.md#log-handler) / [H](checks.md#h) | `BuiltinStdio.eprintln` |
| [`Log.discard`](../../../libraries/Std-v0.1.0/modules/Log.hml#L184) (function) | `(unit -> 'a) -> 'a` | `(unit -> 'a) -> 'a` | [log-discard](rules-effects.md#log-discard) / [H](checks.md#h) | — |
