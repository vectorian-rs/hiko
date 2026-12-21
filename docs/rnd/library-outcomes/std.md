# Std outcome matrix

Part of the [#272 proposal](index.md). Only changed exports are listed; every
unlisted export keeps its baseline signature and behavior ([keep](rules.md#keep)).
Runtime Big-O annotations for **all** functions, including unchanged ones, are in the
[cost catalogs](complexity.md#catalogs).

## Std.List

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`List.nth`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L51) | `'a list -> int -> 'a` | `int -> 'a list -> O<'a>` | [lookup](rules.md#lookup) / [L](checks.md#l) | `BuiltinSystemPanic.panic` |
| [`List.last`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L56) | `'a list -> 'a` | `'a list -> O<'a>` | [lookup](rules.md#lookup) / [L](checks.md#l) | `BuiltinSystemPanic.panic` |
| [`List.take`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L63) | `int -> 'a list -> 'a list` | `int -> 'a list -> R<'a list, List.error>` | [count](rules.md#count) / [L](checks.md#l) | — |
| [`List.drop`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L74) | `int -> 'a list -> 'a list` | `int -> 'a list -> R<'a list, List.error>` | [count](rules.md#count) / [L](checks.md#l) | — |
| [`List.find`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L101) | `('a -> bool) -> 'a list -> 'a` | `('a -> bool) -> 'a list -> O<'a>` | [lookup](rules.md#lookup) / [L](checks.md#l) | `BuiltinSystemPanic.panic` |

## Std.Option

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Option.get_or`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Option.hml#L28) | `'a option -> 'a -> 'a` | `'a -> 'a option -> 'a` (alias of `with_default`) | data-last order | — |
| [`Option.or_else`](https://github.com/vectorian-rs/hiko/blob/e9ce9de4190f70c9b9a17791f7d024f3d2abfb20/libraries/Std-v0.1.0/modules/Option.hml#L32) | — (new) | `(unit -> O<'a>) -> O<'a> -> O<'a>` | fallback only for None | — |
| [`Option.unwrap_or_else`](https://github.com/vectorian-rs/hiko/blob/e9ce9de4190f70c9b9a17791f7d024f3d2abfb20/libraries/Std-v0.1.0/modules/Option.hml#L37) | — (new) | `(unit -> 'a) -> O<'a> -> 'a` | fallback only for None | — |

## Std.Result

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Result.tee`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L59) | `('a -> 'b) -> ('a, 'c) Result.result -> ('a, 'c) Result.result` | `('a -> unit) -> R<'a, 'e> -> R<'a, 'e>` | [tap](rules.md#tap) / [T](checks.md#t) | — |
| [`Result.tee_err`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L70) | `('a -> 'b) -> ('c, 'a) Result.result -> ('c, 'a) Result.result` | `('e -> unit) -> R<'a, 'e> -> R<'a, 'e>` | [tap](rules.md#tap) / [T](checks.md#t) | — |

## Std.Char

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Char.of_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Char.hml#L6) | `int -> char` | `int -> R<char, Char.error>` | [convert](rules.md#convert) / [N](checks.md#n) | `BuiltinChar.of_int` |

## Std.Int

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Int.abs`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int.hml#L6) | `int -> int` | `int -> R<int, Int.error>` | [convert](rules.md#convert) / [N](checks.md#n) | `BuiltinInt.abs` |
| [`Int.of_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int.hml#L8) | `string -> int` | `string -> R<int, Int.error>` | [parse-number](rules.md#parse-number) / [N](checks.md#n) | `BuiltinInt.of_string` |

## Std.Word

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Word.of_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word.hml#L6) | `int -> word` | `int -> R<word, Word.error>` | [convert](rules.md#convert) / [N](checks.md#n) | `BuiltinWord.of_int` |
| [`Word.to_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word.hml#L8) | `word -> int` | `word -> R<int, Word.error>` | [convert](rules.md#convert) / [N](checks.md#n) | `BuiltinWord.to_int` |
| [`Word.of_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word.hml#L10) | `string -> word` | `string -> R<word, Word.error>` | [parse-number](rules.md#parse-number) / [N](checks.md#n) | `BuiltinWord.of_string` |

## Std.Float

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Float.ceil`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float.hml#L8) | `float -> int` | `float -> R<int, Float.error>` | [float-int](rules.md#float-int) / [N](checks.md#n) | `BuiltinFloat.ceil` |
| [`Float.floor`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float.hml#L10) | `float -> int` | `float -> R<int, Float.error>` | [float-int](rules.md#float-int) / [N](checks.md#n) | `BuiltinFloat.floor` |

## Std.Int32

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Int32.of_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L29) | `int -> Int32.t` | `int -> R<Int32.t, Int32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.int32_of_int` |
| [`Int32.checked_of_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L31) | `int -> Int32.t Option.option` | `removed; use Int32.of_int` | [numeric-alias](rules.md#numeric-alias) / [N](checks.md#n) | `BuiltinNumeric.int32_checked_of_int` |
| [`Int32.add`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L40) | `Int32.t -> Int32.t -> Int32.t` | `Int32.t -> Int32.t -> R<Int32.t, Int32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.int32_add` |
| [`Int32.checked_add`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L42) | `Int32.t -> Int32.t -> Int32.t Option.option` | `removed; use Int32.add` | [numeric-alias](rules.md#numeric-alias) / [N](checks.md#n) | `BuiltinNumeric.int32_checked_add` |
| [`Int32.sub`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L53) | `Int32.t -> Int32.t -> Int32.t` | `Int32.t -> Int32.t -> R<Int32.t, Int32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.int32_sub` |
| [`Int32.mul`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L55) | `Int32.t -> Int32.t -> Int32.t` | `Int32.t -> Int32.t -> R<Int32.t, Int32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.int32_mul` |
| [`Int32.div`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L57) | `Int32.t -> Int32.t -> Int32.t` | `Int32.t -> Int32.t -> R<Int32.t, Int32Error.error>` | [divide](rules.md#divide) / [N](checks.md#n) | `BuiltinNumeric.int32_div` |
| [`Int32.rem`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L59) | `Int32.t -> Int32.t -> Int32.t` | `Int32.t -> Int32.t -> R<Int32.t, Int32Error.error>` | [divide](rules.md#divide) / [N](checks.md#n) | `BuiltinNumeric.int32_rem` |
| [`Int32.neg`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L61) | `Int32.t -> Int32.t` | `Int32.t -> R<Int32.t, Int32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.int32_neg` |

## Std.Word32

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Word32.of_word`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L30) | `word -> Word32.t` | `word -> R<Word32.t, Word32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.word32_of_word` |
| [`Word32.checked_of_word`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L32) | `word -> Word32.t Option.option` | `removed; use Word32.of_word` | [numeric-alias](rules.md#numeric-alias) / [N](checks.md#n) | `BuiltinNumeric.word32_checked_of_word` |
| [`Word32.of_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L39) | `int -> Word32.t` | `int -> R<Word32.t, Word32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.word32_of_int` |
| [`Word32.checked_of_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L41) | `int -> Word32.t Option.option` | `removed; use Word32.of_int` | [numeric-alias](rules.md#numeric-alias) / [N](checks.md#n) | `BuiltinNumeric.word32_checked_of_int` |
| [`Word32.add`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L53) | `Word32.t -> Word32.t -> Word32.t` | `Word32.t -> Word32.t -> R<Word32.t, Word32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.word32_add` |
| [`Word32.checked_add`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L55) | `Word32.t -> Word32.t -> Word32.t Option.option` | `removed; use Word32.add` | [numeric-alias](rules.md#numeric-alias) / [N](checks.md#n) | `BuiltinNumeric.word32_checked_add` |
| [`Word32.sub`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L64) | `Word32.t -> Word32.t -> Word32.t` | `Word32.t -> Word32.t -> R<Word32.t, Word32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.word32_sub` |
| [`Word32.mul`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L66) | `Word32.t -> Word32.t -> Word32.t` | `Word32.t -> Word32.t -> R<Word32.t, Word32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.word32_mul` |
| [`Word32.div`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L68) | `Word32.t -> Word32.t -> Word32.t` | `Word32.t -> Word32.t -> R<Word32.t, Word32Error.error>` | [divide](rules.md#divide) / [N](checks.md#n) | `BuiltinNumeric.word32_div` |
| [`Word32.rem`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L70) | `Word32.t -> Word32.t -> Word32.t` | `Word32.t -> Word32.t -> R<Word32.t, Word32Error.error>` | [divide](rules.md#divide) / [N](checks.md#n) | `BuiltinNumeric.word32_rem` |

## Std.Time

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Time.duration`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L10) (datatype) | `datatype duration = Dur of int` | `opaque type; representation/constructor private` | [sealed](rules.md#sealed) / [P](checks.md#p) | — |
| [`Time.Dur`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L10) (constructor) | `int -> Time.duration` | `private; use Time.from_ms/from_s` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Time.now`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L12) | `unit -> Time.instant` | `unit -> R<Time.instant, Time.error>` | [clock](rules.md#clock) / [D](checks.md#d) | `BuiltinTime.epoch_ms` |
| [`Time.from_ms`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L16) | `int -> Time.duration` | `int -> R<Time.duration, Time.error>` | [time-checked](rules.md#time-checked) / [D](checks.md#d) | `BuiltinSystemPanic.panic` |
| [`Time.from_s`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L18) | `int -> Time.duration` | `int -> R<Time.duration, Time.error>` | [time-checked](rules.md#time-checked) / [D](checks.md#d) | — |
| [`Time.diff`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L24) | `Time.instant * Time.instant -> Time.duration Option.option` | `Time.instant * Time.instant -> R<O<Time.duration>, Time.error>` | [time-option](rules.md#time-option) / [D](checks.md#d) | — |
| [`Time.shift`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L31) | `Time.instant * Time.duration -> Time.instant` | `Time.instant * Time.duration -> R<Time.instant, Time.error>` | [time-checked](rules.md#time-checked) / [D](checks.md#d) | — |
| [`Time.elapsed`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L33) | `Time.monotonic * Time.monotonic -> Time.duration Option.option` | `Time.monotonic * Time.monotonic -> R<O<Time.duration>, Time.error>` | [time-option](rules.md#time-option) / [D](checks.md#d) | — |
| [`Time.add_duration`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L44) | `Time.duration * Time.duration -> Time.duration` | `Time.duration * Time.duration -> R<Time.duration, Time.error>` | [time-checked](rules.md#time-checked) / [D](checks.md#d) | — |
| [`Time.sub_duration`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L46) | `Time.duration * Time.duration -> Time.duration Option.option` | `Time.duration * Time.duration -> R<O<Time.duration>, Time.error>` | [time-option](rules.md#time-option) / [D](checks.md#d) | — |
| [`Time.sleep`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L53) | `Time.duration -> unit` | `Time.duration -> R<unit, Time.error>` | [sleep](rules.md#sleep) / [D](checks.md#d) | `BuiltinTime.sleep` |

## Std.Date

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Date.timezone`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L6) (datatype) | `datatype timezone = Tz of string` | `opaque type; representation/constructor private` | [sealed](rules.md#sealed) / [P](checks.md#p) | — |
| [`Date.Tz`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L6) (constructor) | `string -> Date.timezone` | `private; use checked Date constructors` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Date.date`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L8) (datatype) | `datatype date = Dt of string` | `opaque type; representation/constructor private` | [sealed](rules.md#sealed) / [P](checks.md#p) | — |
| [`Date.Dt`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L8) (constructor) | `string -> Date.date` | `private; use checked Date constructors` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Date.local_timezone`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L12) | `unit -> Date.timezone Option.option` | `unit -> R<Date.timezone, Date.error>` | [local-zone](rules.md#local-zone) / [D](checks.md#d) | `BuiltinDate.local_tz` |
| [`Date.timezone_of`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L22) | `string -> Date.timezone Option.option` | `string -> R<Date.timezone, Date.error>` | [date-parse](rules.md#date-parse) / [D](checks.md#d) | `BuiltinDate.timezone_of` |
| [`Date.fixed_offset`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L32) | `int -> Date.timezone` | `int -> R<Date.timezone, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.fixed_offset` |
| [`Date.utc_now`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L36) | `unit -> Date.date` | `unit -> R<Date.date, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.utc_now` |
| [`Date.now_in`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L38) | `Date.timezone -> Date.date` | `Date.timezone -> R<Date.date, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.now_in` |
| [`Date.from_instant`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L40) | `Time.instant * Date.timezone -> Date.date` | `Time.instant * Date.timezone -> R<Date.date, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.from_instant` |
| [`Date.to_instant`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L42) | `Date.date -> Time.instant` | `Date.date -> R<Time.instant, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.to_epoch_ms` |
| [`Date.to_timezone`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L44) | `Date.date -> Date.timezone` | `Date.date -> R<Date.timezone, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.to_timezone` |
| [`Date.in_timezone`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L46) | `Date.date * Date.timezone -> Date.date` | `Date.date * Date.timezone -> R<Date.date, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.in_timezone` |
| [`Date.to_rfc3339`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L66) | `Date.date -> string` | `Date.date -> R<string, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.to_rfc3339` |
| [`Date.to_rfc2822`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L68) | `Date.date -> string` | `Date.date -> R<string, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.to_rfc2822` |
| [`Date.format`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L70) | `string * Date.date -> string` | `string * Date.date -> R<string, Date.error>` | [date-op](rules.md#date-op) / [D](checks.md#d) | `BuiltinDate.format` |
| [`Date.parse_rfc3339`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L72) | `string -> Date.date Option.option` | `string -> R<Date.date, Date.error>` | [date-parse](rules.md#date-parse) / [D](checks.md#d) | `BuiltinDate.parse_rfc3339` |
| [`Date.parse_rfc9557`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L82) | `string -> Date.date Option.option` | `string -> R<Date.date, Date.error>` | [date-parse](rules.md#date-parse) / [D](checks.md#d) | `BuiltinDate.parse_rfc9557` |

## Std.Bytes

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Bytes.to_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Bytes.hml#L8) | `bytes -> string` | `bytes -> R<string, Bytes.error>` | [utf8](rules.md#utf8) / [B](checks.md#b) | `BuiltinBytes.to_string` |
| [`Bytes.get`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Bytes.hml#L12) | `int -> bytes -> int` | `int -> bytes -> O<int>` | [byte-lookup](rules.md#byte-lookup) / [B](checks.md#b) | `BuiltinBytes.get` |
| [`Bytes.slice`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Bytes.hml#L14) | `int -> int -> bytes -> bytes` | `int -> int -> bytes -> R<bytes, Bytes.error>` | [range](rules.md#range) / [B](checks.md#b) | `BuiltinBytes.slice` |

## Std.String

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`String.substring`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/String.hml#L20) | `int -> int -> string -> string` | `int -> int -> string -> R<string, String.error>` | [range](rules.md#range) / [B](checks.md#b) | `BuiltinString.substring` |

## Std.Env

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Env.get`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Env.hml#L8) | `string -> string` | `string -> R<O<string>, Env.error>` | [env](rules.md#env) / [E](checks.md#e) | `BuiltinEnv.get` |

## Std.Stdio

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Stdio.print`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Stdio.hml#L13) | `string -> unit` | `string -> R<unit, Stdio.error>` | [stdio](rules.md#stdio) / [S](checks.md#s) | `BuiltinStdio.print` |
| [`Stdio.println`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Stdio.hml#L15) | `string -> unit` | `string -> R<unit, Stdio.error>` | [stdio](rules.md#stdio) / [S](checks.md#s) | `BuiltinStdio.println` |
| [`Stdio.eprint`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Stdio.hml#L17) | `string -> unit` | `string -> R<unit, Stdio.error>` | [stdio](rules.md#stdio) / [S](checks.md#s) | `BuiltinStdio.eprint` |
| [`Stdio.eprintln`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Stdio.hml#L19) | `string -> unit` | `string -> R<unit, Stdio.error>` | [stdio](rules.md#stdio) / [S](checks.md#s) | `BuiltinStdio.eprintln` |
| [`Stdio.read_line`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Stdio.hml#L21) | `unit -> string` | `unit -> R<O<string>, Stdio.error>` | [stdin](rules.md#stdin) / [S](checks.md#s) | `BuiltinStdio.read_line` |
| [`Stdio.read_stdin`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Stdio.hml#L23) | `unit -> string` | `unit -> R<string, Stdio.error>` | [stdin](rules.md#stdin) / [S](checks.md#s) | `BuiltinStdio.read_stdin` |

## Std.Filesystem

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Filesystem.ReadText`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L5) (effect) | `effect ReadText of string` | `effect ReadText of string => R<string, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.ReadBytes`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L7) (effect) | `effect ReadBytes of string` | `effect ReadBytes of string => R<bytes, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.WriteText`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L9) (effect) | `effect WriteText of string * string` | `effect WriteText of string * string => R<unit, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.Exists`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L11) (effect) | `effect Exists of string` | `effect Exists of string => R<bool, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.ListEntries`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L13) (effect) | `effect ListEntries of string` | `effect ListEntries of string => R<string list, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.Remove`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L15) (effect) | `effect Remove of string` | `effect Remove of string => R<unit, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.CreateDirectory`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L17) (effect) | `effect CreateDirectory of string` | `effect CreateDirectory of string => R<unit, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.IsDirectory`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L19) (effect) | `effect IsDirectory of string` | `effect IsDirectory of string => R<bool, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.IsRegularFile`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L21) (effect) | `effect IsRegularFile of string` | `effect IsRegularFile of string => R<bool, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.GlobMatches`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L23) (effect) | `effect GlobMatches of string` | `effect GlobMatches of string => R<string list, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.Walk`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L25) (effect) | `effect Walk of string` | `effect Walk of string => R<string list, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.read_text`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L27) | `string -> string` | `string -> R<string, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.read_bytes`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L29) | `string -> bytes` | `string -> R<bytes, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.write_text`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L31) | `string -> string -> unit` | `string -> string -> R<unit, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.exists`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L33) | `string -> bool` | `string -> R<bool, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.list_entries`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L35) | `string -> string list` | `string -> R<string list, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.remove`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L37) | `string -> unit` | `string -> R<unit, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.create_directory`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L39) | `string -> unit` | `string -> R<unit, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.is_directory`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L41) | `string -> bool` | `string -> R<bool, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.is_regular_file`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L43) | `string -> bool` | `string -> R<bool, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.glob_matches`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L45) | `string -> string list` | `string -> R<string list, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.walk`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L47) | `string -> string list` | `string -> R<string list, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |

## Std.Exec

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Exec.run`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Exec.hml#L11) | `string -> string list -> int * string * string` | `string -> string list -> R<Exec.status * string * string, Exec.error>` | [exec](rules.md#exec) / [X](checks.md#x) | `BuiltinExec.exec` |

## Std.Json

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Json.parse`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L15) | `string -> BuiltinJson.json` | `string -> R<Json.json, Json.error>` | [json-parse](rules.md#json-parse) / [J](checks.md#j) | `BuiltinJson.parse` |
| [`Json.to_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L18) | `BuiltinJson.json -> string` | `Json.json -> R<string, Json.error>` | [json-write](rules.md#json-write) / [J](checks.md#j) | `BuiltinJson.to_string` |
| [`Json.get`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L20) | `string -> string -> string` | `Json.path_part list -> Json.json -> R<O<Json.json>, Json.error>` | [json-get](rules.md#json-get) / [J](checks.md#j) | `BuiltinJson.get` |
| [`Json.keys`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L22) | `string -> string list` | `Json.json -> R<string list, Json.error>` | [json-keys](rules.md#json-keys) / [J](checks.md#j) | `BuiltinJson.keys` |
| [`Json.length`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L24) | `string -> int` | `Json.json -> R<int, Json.error>` | [json-length](rules.md#json-length) / [J](checks.md#j) | `BuiltinJson.length` |

## Std.JsonReader

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`JsonReader.of_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L10) | `string -> BuiltinJsonReader.reader` | `string -> JsonReader.reader` | [reader-start](rules.md#reader-start) / [J](checks.md#j) | `BuiltinJsonReader.of_string` |
| [`JsonReader.kind`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L11) | `BuiltinJsonReader.reader -> string` | `JsonReader.reader -> R<string, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.kind` |
| [`JsonReader.begin_object`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L12) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.begin_object` |
| [`JsonReader.begin_array`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L13) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.begin_array` |
| [`JsonReader.next_field`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L14) | `BuiltinJsonReader.reader -> string Option.option` | `JsonReader.reader -> R<string Option.option, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.next_field` |
| [`JsonReader.find_next_field`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L16) | `string -> BuiltinJsonReader.reader -> bool` | `string -> JsonReader.reader -> R<bool, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.find_next_field` |
| [`JsonReader.next_item`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L17) | `BuiltinJsonReader.reader -> bool` | `JsonReader.reader -> R<bool, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.next_item` |
| [`JsonReader.read_null`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L18) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_null` |
| [`JsonReader.read_bool`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L19) | `BuiltinJsonReader.reader -> bool` | `JsonReader.reader -> R<bool, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_bool` |
| [`JsonReader.read_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L20) | `BuiltinJsonReader.reader -> string` | `JsonReader.reader -> R<string, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_string` |
| [`JsonReader.read_number_text`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L21) | `BuiltinJsonReader.reader -> string` | `JsonReader.reader -> R<string, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_number_text` |
| [`JsonReader.read_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L22) | `BuiltinJsonReader.reader -> int` | `JsonReader.reader -> R<int, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_int` |
| [`JsonReader.read_word`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L23) | `BuiltinJsonReader.reader -> word` | `JsonReader.reader -> R<word, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_word` |
| [`JsonReader.read_float`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L24) | `BuiltinJsonReader.reader -> float` | `JsonReader.reader -> R<float, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_float` |
| [`JsonReader.skip`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L25) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.skip` |
| [`JsonReader.finish_object`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L26) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.finish_object` |
| [`JsonReader.finish_array`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L27) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.finish_array` |
| [`JsonReader.finish`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L28) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> R<unit, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.finish` |
| [`JsonReader.close`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L29) | `BuiltinJsonReader.reader -> unit` | `JsonReader.reader -> unit` | [reader-close](rules.md#reader-close) / [J](checks.md#j) | `BuiltinJsonReader.close` |
| [`JsonReader.read_json_text`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L34) | `BuiltinJsonReader.reader -> string` | `JsonReader.reader -> R<string, JsonReader.error>` | [reader](rules.md#reader) / [J](checks.md#j) | `BuiltinJsonReader.read_json_text` |

## Std.Random

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Random.entropy`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Random.hml#L14) | `int -> bytes` | `int -> R<bytes, RandomError.error>` | [entropy](rules.md#entropy) / [G](checks.md#g) | `BuiltinRandom.random_bytes` |
| [`Random.bytes`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Random.hml#L18) | `int -> Random.t -> bytes * Random.t` | `int -> Random.t -> R<bytes * Random.t, RandomError.error>` | [random](rules.md#random) / [G](checks.md#g) | `BuiltinRandom.bytes` |
| [`Random.int_between`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Random.hml#L20) | `int -> Random.t -> int * Random.t` | `int -> Random.t -> R<int * Random.t, RandomError.error>` | [random](rules.md#random) / [G](checks.md#g) | `BuiltinRandom.int` |

## Std.Regex

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Regex.matches`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Regex.hml#L9) | `string -> string -> bool` | `string -> string -> R<bool, Regex.error>` | [regex](rules.md#regex) / [G](checks.md#g) | `BuiltinRegex.match` |
| [`Regex.replace`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Regex.hml#L11) | `string -> string -> string -> string` | `string -> string -> string -> R<string, Regex.error>` | [regex](rules.md#regex) / [G](checks.md#g) | `BuiltinRegex.replace` |

## Std.Fiber

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`FiberInternal.reverse_into`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L8) | `'a list -> 'a list -> 'a list` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`FiberInternal.spawn_all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L13) | `(unit -> 'a) list -> ('a pid) list` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinFiber.spawn` |
| [`FiberInternal.cancel_all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L25) | `('a pid) list -> unit` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinFiber.cancel` |
| [`FiberInternal.remove_first`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L35) | `'a pid -> ('a pid) list -> ('a pid) list` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`FiberInternal.reap_all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L40) | `('a pid) list -> unit` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinFiber.await_result` |
| [`Fiber.error`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L56) (type) | `type error = BuiltinFiber.error` | `module-owned error; Child of Fiber.child_error \| InvalidCount of int \| EmptyInput` | [fiber-error](rules.md#fiber-error) / [C](checks.md#c) | `BuiltinFiber.error` |
| [`Fiber.render_error`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L58) | `BuiltinFiber.error -> string` | `Fiber.error -> string` | [fiber-error](rules.md#fiber-error) / [C](checks.md#c) | `BuiltinFiber.AlreadyJoined`, `BuiltinFiber.Cancelled`, `BuiltinFiber.FuelExhausted`, `BuiltinFiber.HeapObjectLimitExceeded`, `BuiltinFiber.RuntimeError`, `BuiltinInt.to_string` |
| [`Fiber.join`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L68) | `'a pid -> ('a, BuiltinFiber.error) Result.result` | `'a pid -> ('a, Fiber.error) Result.result` | [fiber](rules.md#fiber) / [C](checks.md#c) | `BuiltinFiber.Err`, `BuiltinFiber.Ok`, `BuiltinFiber.await_result` |
| [`Fiber.join_all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L83) | `('a pid) list -> ('a list, BuiltinFiber.error) Result.result` | `('a pid) list -> ('a list, Fiber.error) Result.result` | [fiber](rules.md#fiber) / [C](checks.md#c) | `BuiltinFiber.Err`, `BuiltinFiber.Ok`, `BuiltinFiber.await_all` |
| [`Fiber.both`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L89) | `(unit -> 'a) * (unit -> 'b) -> ('a * 'b, BuiltinFiber.error) Result.result` | `(unit -> 'a) * (unit -> 'b) -> ('a * 'b, Fiber.error) Result.result` | [fiber](rules.md#fiber) / [C](checks.md#c) | `BuiltinFiber.spawn`, `BuiltinSystemPanic.panic` |
| [`Fiber.all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L101) | `(unit -> 'a) list -> ('a list, BuiltinFiber.error) Result.result` | `(unit -> 'a) list -> ('a list, Fiber.error) Result.result` | [fiber](rules.md#fiber) / [C](checks.md#c) | `BuiltinSystemPanic.panic` |
| [`Fiber.first`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L114) | `(unit -> 'a) * (unit -> 'a) -> ('a, BuiltinFiber.error) Result.result` | `(unit -> 'a) * (unit -> 'a) -> ('a, Fiber.error) Result.result` | [fiber](rules.md#fiber) / [C](checks.md#c) | `BuiltinFiber.await_result`, `BuiltinFiber.cancel`, `BuiltinFiber.spawn`, `BuiltinFiber.wait_any` |
| [`Fiber.any`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L126) | `(unit -> 'a) list -> ('a, BuiltinFiber.error) Result.result` | `(unit -> 'a) list -> ('a, Fiber.error) Result.result` | [fiber](rules.md#fiber) / [C](checks.md#c) | `BuiltinFiber.RuntimeError`, `BuiltinFiber.wait_any` |

## Std.Format

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Format.bool_to_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L11) | `bool -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Format.item_to_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L13) | `string -> Format.fmt_item -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinFloat.to_string`, `BuiltinInt.to_string` |
| [`Format.format_loop`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L21) | `string -> int -> int -> Format.fmt_item list -> string -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinString.substring` |
| [`Format.format`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L38) | `string -> Format.fmt_item list -> string` | `string -> Format.fmt_item list -> R<string, Format.error>` | [format](rules.md#format) / [V](checks.md#v) | `BuiltinString.length` |
| [`Format.spaces`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L40) | `int -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Format.row_with_widths`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L64) | `int list -> string list -> string list` | `int list -> string list -> R<string list, Format.error>` | [widths](rules.md#widths) / [V](checks.md#v) | `BuiltinString.length`, `BuiltinString.substring` |

## Std.Log

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Log.parse_level`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L47) | `string -> Log.level Option.option` | `string -> R<Log.level, Log.error>` | [log-level](rules.md#log-level) / [H](checks.md#h) | `BuiltinString.lower`, `BuiltinString.trim` |
| [`Log.from_env`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L59) | `string -> Log.level -> Log.level` | `string -> R<O<Log.level>, Log.error>` | [log-env](rules.md#log-env) / [H](checks.md#h) | `BuiltinEnv.get` |
| [`Log.pad_right`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L64) | `int -> string -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinString.length` |
| [`Log.two`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L67) | `int -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinInt.to_string` |
| [`Log.concat`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L69) | `string list -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinString.join` |
| [`Log.civil`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L75) | `int -> int * int * int` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Log.timestamp`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L91) | `int -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinInt.to_string` |
| [`Log.format_line`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L103) | `int * Log.level * string * string -> string` | `int * Log.level * string * string -> R<string, Log.error>` | [log-format](rules.md#log-format) / [H](checks.md#h) | — |
| [`Log.field_parts`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L109) | `(string * string) list -> string list` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Log.now_ms`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L126) | `unit -> int` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinTime.epoch_ms` |
| [`Log.log`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L135) | `Log.logger -> Log.level -> string -> unit` | `Log.logger -> Log.level -> string -> R<unit, Log.error>` | [log-output](rules.md#log-output) / [H](checks.md#h) | `BuiltinStdio.eprintln` |
| [`Log.trace`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L140) | `Log.logger -> string -> unit` | `Log.logger -> string -> R<unit, Log.error>` | [log-output](rules.md#log-output) / [H](checks.md#h) | — |
| [`Log.debug`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L142) | `Log.logger -> string -> unit` | `Log.logger -> string -> R<unit, Log.error>` | [log-output](rules.md#log-output) / [H](checks.md#h) | — |
| [`Log.info`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L144) | `Log.logger -> string -> unit` | `Log.logger -> string -> R<unit, Log.error>` | [log-output](rules.md#log-output) / [H](checks.md#h) | — |
| [`Log.warn`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L146) | `Log.logger -> string -> unit` | `Log.logger -> string -> R<unit, Log.error>` | [log-output](rules.md#log-output) / [H](checks.md#h) | — |
| [`Log.error`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L148) | `Log.logger -> string -> unit` | `Log.logger -> string -> R<unit, Log.error>` | [log-output](rules.md#log-output) / [H](checks.md#h) | — |
| [`Log.LogEvent`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L152) (effect) | `effect LogEvent of level * string * string` | `effect LogEvent of level * string * string => R<unit, Log.error>` | [log-event](rules.md#log-event) / [H](checks.md#h) | — |
| [`Log.emit`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L154) | `Log.level -> string -> string -> unit` | `Log.level -> string -> string -> R<unit, Log.error>` | [log-event](rules.md#log-event) / [H](checks.md#h) | — |
| [`Log.emit_trace`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L156) | `string -> string -> unit` | `string -> string -> R<unit, Log.error>` | [log-event](rules.md#log-event) / [H](checks.md#h) | — |
| [`Log.emit_debug`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L158) | `string -> string -> unit` | `string -> string -> R<unit, Log.error>` | [log-event](rules.md#log-event) / [H](checks.md#h) | — |
| [`Log.emit_info`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L160) | `string -> string -> unit` | `string -> string -> R<unit, Log.error>` | [log-event](rules.md#log-event) / [H](checks.md#h) | — |
| [`Log.emit_warn`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L162) | `string -> string -> unit` | `string -> string -> R<unit, Log.error>` | [log-event](rules.md#log-event) / [H](checks.md#h) | — |
| [`Log.emit_error`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L164) | `string -> string -> unit` | `string -> string -> R<unit, Log.error>` | [log-event](rules.md#log-event) / [H](checks.md#h) | — |
| [`Log.handle_with`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L167) | `(string -> unit) -> Log.level -> (unit -> 'a) -> 'a` | `(string -> R<unit, Log.error>) -> Log.level -> (unit -> 'a) -> 'a` | [log-handler](rules.md#log-handler) / [H](checks.md#h) | — |
| [`Log.to_stderr`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L182) | `Log.level -> (unit -> 'a) -> 'a` | `Log.level -> (unit -> 'a) -> 'a` | [log-handler](rules.md#log-handler) / [H](checks.md#h) | `BuiltinStdio.eprintln` |
| [`Log.discard`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L184) | `(unit -> 'a) -> 'a` | `(unit -> 'a) -> 'a` | [log-discard](rules.md#log-discard) / [H](checks.md#h) | — |

No existing export changes in: Std.Option, Std.Either, Std.Float32, Std.Path, Std.System,
Std.Testing. New declarations are listed in the [index](index.md#new-declarations).
