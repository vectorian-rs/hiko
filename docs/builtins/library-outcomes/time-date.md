# time / date outcome matrix

**Proposal, not implemented.** See [scope and notation](index.md),
[rules](rules.md), [native boundaries](boundaries.md) and [checks](checks.md).
Baseline: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`.

## Std.Time

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Time.instant`](../../../libraries/Std-v0.1.0/modules/Time.hml#L6) (datatype) | `datatype instant = Instant of int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Time.Instant`](../../../libraries/Std-v0.1.0/modules/Time.hml#L6) (constructor) | `int -> Time.instant` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Time.monotonic`](../../../libraries/Std-v0.1.0/modules/Time.hml#L8) (datatype) | `datatype monotonic = Monotonic of int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Time.Monotonic`](../../../libraries/Std-v0.1.0/modules/Time.hml#L8) (constructor) | `int -> Time.monotonic` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Time.duration`](../../../libraries/Std-v0.1.0/modules/Time.hml#L10) (datatype) | `datatype duration = Dur of int` | `opaque type; representation/constructor private` | [sealed](rules.md#sealed) / [P](checks.md#p) | — |
| [`Time.Dur`](../../../libraries/Std-v0.1.0/modules/Time.hml#L10) (constructor) | `int -> Time.duration` | `private; use Time.from_ms/from_s` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Time.now`](../../../libraries/Std-v0.1.0/modules/Time.hml#L12) (function) | `unit -> Time.instant` | `unit -> R<Time.instant, Time.error>` | [clock](rules.md#clock) / [D](checks.md#d) | `BuiltinTime.epoch_ms` |
| [`Time.monotonic_now`](../../../libraries/Std-v0.1.0/modules/Time.hml#L14) (function) | `unit -> Time.monotonic` | `unit -> Time.monotonic` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinTime.monotonic_ms` |
| [`Time.from_ms`](../../../libraries/Std-v0.1.0/modules/Time.hml#L16) (function) | `int -> Time.duration` | `int -> R<Time.duration, Time.error>` | [time-checked](rules.md#time-checked) / [D](checks.md#d) | `BuiltinSystemPanic.panic` |
| [`Time.from_s`](../../../libraries/Std-v0.1.0/modules/Time.hml#L18) (function) | `int -> Time.duration` | `int -> R<Time.duration, Time.error>` | [time-checked](rules.md#time-checked) / [D](checks.md#d) | — |
| [`Time.to_epoch_ms`](../../../libraries/Std-v0.1.0/modules/Time.hml#L20) (function) | `Time.instant -> int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Time.of_epoch_ms`](../../../libraries/Std-v0.1.0/modules/Time.hml#L22) (function) | `int -> Time.instant` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Time.diff`](../../../libraries/Std-v0.1.0/modules/Time.hml#L24) (function) | `Time.instant * Time.instant -> Time.duration Option.option` | `Time.instant * Time.instant -> R<O<Time.duration>, Time.error>` | [time-option](rules.md#time-option) / [D](checks.md#d) | — |
| [`Time.shift`](../../../libraries/Std-v0.1.0/modules/Time.hml#L31) (function) | `Time.instant * Time.duration -> Time.instant` | `Time.instant * Time.duration -> R<Time.instant, Time.error>` | [time-checked](rules.md#time-checked) / [D](checks.md#d) | — |
| [`Time.elapsed`](../../../libraries/Std-v0.1.0/modules/Time.hml#L33) (function) | `Time.monotonic * Time.monotonic -> Time.duration Option.option` | `Time.monotonic * Time.monotonic -> R<O<Time.duration>, Time.error>` | [time-option](rules.md#time-option) / [D](checks.md#d) | — |
| [`Time.to_ms`](../../../libraries/Std-v0.1.0/modules/Time.hml#L40) (function) | `Time.duration -> int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Time.to_s`](../../../libraries/Std-v0.1.0/modules/Time.hml#L42) (function) | `Time.duration -> int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Time.add_duration`](../../../libraries/Std-v0.1.0/modules/Time.hml#L44) (function) | `Time.duration * Time.duration -> Time.duration` | `Time.duration * Time.duration -> R<Time.duration, Time.error>` | [time-checked](rules.md#time-checked) / [D](checks.md#d) | — |
| [`Time.sub_duration`](../../../libraries/Std-v0.1.0/modules/Time.hml#L46) (function) | `Time.duration * Time.duration -> Time.duration Option.option` | `Time.duration * Time.duration -> R<O<Time.duration>, Time.error>` | [time-option](rules.md#time-option) / [D](checks.md#d) | — |
| [`Time.sleep`](../../../libraries/Std-v0.1.0/modules/Time.hml#L53) (function) | `Time.duration -> unit` | `Time.duration -> R<unit, Time.error>` | [sleep](rules.md#sleep) / [D](checks.md#d) | `BuiltinTime.sleep` |

## Std.Date

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Date.timezone`](../../../libraries/Std-v0.1.0/modules/Date.hml#L6) (datatype) | `datatype timezone = Tz of string` | `opaque type; representation/constructor private` | [sealed](rules.md#sealed) / [P](checks.md#p) | — |
| [`Date.Tz`](../../../libraries/Std-v0.1.0/modules/Date.hml#L6) (constructor) | `string -> Date.timezone` | `private; use checked Date constructors` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Date.date`](../../../libraries/Std-v0.1.0/modules/Date.hml#L8) (datatype) | `datatype date = Dt of string` | `opaque type; representation/constructor private` | [sealed](rules.md#sealed) / [P](checks.md#p) | — |
| [`Date.Dt`](../../../libraries/Std-v0.1.0/modules/Date.hml#L8) (constructor) | `string -> Date.date` | `private; use checked Date constructors` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Date.utc`](../../../libraries/Std-v0.1.0/modules/Date.hml#L10) (value) | `Date.timezone` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinDate.utc_tz` |
| [`Date.local_timezone`](../../../libraries/Std-v0.1.0/modules/Date.hml#L12) (function) | `unit -> Date.timezone Option.option` | `unit -> R<Date.timezone, Date.error>` | [local-zone](rules.md#local-zone) / [D](checks.md#d) | `BuiltinDate.local_tz` |
| [`Date.timezone_of`](../../../libraries/Std-v0.1.0/modules/Date.hml#L22) (function) | `string -> Date.timezone Option.option` | `string -> R<Date.timezone, Date.error>` | [date-parse](rules.md#date-parse) / [D](checks.md#d) | `BuiltinDate.timezone_of` |
| [`Date.fixed_offset`](../../../libraries/Std-v0.1.0/modules/Date.hml#L32) (function) | `int -> Date.timezone` | `int -> R<Date.timezone, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.fixed_offset` |
| [`Date.timezone_name`](../../../libraries/Std-v0.1.0/modules/Date.hml#L34) (function) | `Date.timezone -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Date.utc_now`](../../../libraries/Std-v0.1.0/modules/Date.hml#L36) (function) | `unit -> Date.date` | `unit -> R<Date.date, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.utc_now` |
| [`Date.now_in`](../../../libraries/Std-v0.1.0/modules/Date.hml#L38) (function) | `Date.timezone -> Date.date` | `Date.timezone -> R<Date.date, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.now_in` |
| [`Date.from_instant`](../../../libraries/Std-v0.1.0/modules/Date.hml#L40) (function) | `Time.instant * Date.timezone -> Date.date` | `Time.instant * Date.timezone -> R<Date.date, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.from_instant` |
| [`Date.to_instant`](../../../libraries/Std-v0.1.0/modules/Date.hml#L42) (function) | `Date.date -> Time.instant` | `Date.date -> R<Time.instant, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.to_epoch_ms` |
| [`Date.to_timezone`](../../../libraries/Std-v0.1.0/modules/Date.hml#L44) (function) | `Date.date -> Date.timezone` | `Date.date -> R<Date.timezone, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.to_timezone` |
| [`Date.in_timezone`](../../../libraries/Std-v0.1.0/modules/Date.hml#L46) (function) | `Date.date * Date.timezone -> Date.date` | `Date.date * Date.timezone -> R<Date.date, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.in_timezone` |
| [`Date.year`](../../../libraries/Std-v0.1.0/modules/Date.hml#L48) (function) | `Date.date -> int` | `Date.date -> R<int, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.year` |
| [`Date.month`](../../../libraries/Std-v0.1.0/modules/Date.hml#L50) (function) | `Date.date -> int` | `Date.date -> R<int, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.month` |
| [`Date.day`](../../../libraries/Std-v0.1.0/modules/Date.hml#L52) (function) | `Date.date -> int` | `Date.date -> R<int, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.day` |
| [`Date.hour`](../../../libraries/Std-v0.1.0/modules/Date.hml#L54) (function) | `Date.date -> int` | `Date.date -> R<int, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.hour` |
| [`Date.minute`](../../../libraries/Std-v0.1.0/modules/Date.hml#L56) (function) | `Date.date -> int` | `Date.date -> R<int, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.minute` |
| [`Date.second`](../../../libraries/Std-v0.1.0/modules/Date.hml#L58) (function) | `Date.date -> int` | `Date.date -> R<int, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.second` |
| [`Date.millisecond`](../../../libraries/Std-v0.1.0/modules/Date.hml#L60) (function) | `Date.date -> int` | `Date.date -> R<int, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.millisecond` |
| [`Date.weekday`](../../../libraries/Std-v0.1.0/modules/Date.hml#L62) (function) | `Date.date -> int` | `Date.date -> R<int, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.weekday` |
| [`Date.to_rfc9557`](../../../libraries/Std-v0.1.0/modules/Date.hml#L64) (function) | `Date.date -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Date.to_rfc3339`](../../../libraries/Std-v0.1.0/modules/Date.hml#L66) (function) | `Date.date -> string` | `Date.date -> R<string, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.to_rfc3339` |
| [`Date.to_rfc2822`](../../../libraries/Std-v0.1.0/modules/Date.hml#L68) (function) | `Date.date -> string` | `Date.date -> R<string, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.to_rfc2822` |
| [`Date.format`](../../../libraries/Std-v0.1.0/modules/Date.hml#L70) (function) | `string * Date.date -> string` | `string * Date.date -> R<string, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.format` |
| [`Date.parse_rfc3339`](../../../libraries/Std-v0.1.0/modules/Date.hml#L72) (function) | `string -> Date.date Option.option` | `string -> R<Date.date, Date.error>` | [date-parse](rules.md#date-parse) / [D](checks.md#d) | `BuiltinDate.parse_rfc3339` |
| [`Date.parse_rfc9557`](../../../libraries/Std-v0.1.0/modules/Date.hml#L82) (function) | `string -> Date.date Option.option` | `string -> R<Date.date, Date.error>` | [date-parse](rules.md#date-parse) / [D](checks.md#d) | `BuiltinDate.parse_rfc9557` |
