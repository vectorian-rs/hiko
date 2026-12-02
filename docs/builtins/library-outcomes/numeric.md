# numeric outcome matrix

**Proposal, not implemented.** See [scope and notation](index.md),
[rules](rules.md), [native boundaries](boundaries.md) and [checks](checks.md).
Baseline: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`.

## Std.Char

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Char.of_int`](../../../libraries/Std-v0.1.0/modules/Char.hml#L6) (function) | `int -> char` | `int -> R<char, Char.error>` | [convert](rules.md#convert) / [N](checks.md#n) | `BuiltinChar.of_int` |
| [`Char.to_int`](../../../libraries/Std-v0.1.0/modules/Char.hml#L8) (function) | `char -> int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinChar.to_int` |

## Std.Int

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Int.abs`](../../../libraries/Std-v0.1.0/modules/Int.hml#L6) (function) | `int -> int` | `int -> R<int, Int.error>` | [convert](rules.md#convert) / [N](checks.md#n) | `BuiltinInt.abs` |
| [`Int.of_string`](../../../libraries/Std-v0.1.0/modules/Int.hml#L8) (function) | `string -> int` | `string -> R<int, Int.error>` | [parse-number](rules.md#parse-number) / [N](checks.md#n) | `BuiltinInt.of_string` |
| [`Int.to_string`](../../../libraries/Std-v0.1.0/modules/Int.hml#L10) (function) | `int -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinInt.to_string` |

## Std.Word

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Word.of_int`](../../../libraries/Std-v0.1.0/modules/Word.hml#L6) (function) | `int -> word` | `int -> R<word, Word.error>` | [convert](rules.md#convert) / [N](checks.md#n) | `BuiltinWord.of_int` |
| [`Word.to_int`](../../../libraries/Std-v0.1.0/modules/Word.hml#L8) (function) | `word -> int` | `word -> R<int, Word.error>` | [convert](rules.md#convert) / [N](checks.md#n) | `BuiltinWord.to_int` |
| [`Word.of_string`](../../../libraries/Std-v0.1.0/modules/Word.hml#L10) (function) | `string -> word` | `string -> R<word, Word.error>` | [parse-number](rules.md#parse-number) / [N](checks.md#n) | `BuiltinWord.of_string` |
| [`Word.to_string`](../../../libraries/Std-v0.1.0/modules/Word.hml#L12) (function) | `word -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinWord.to_string` |

## Std.Float

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Float.abs`](../../../libraries/Std-v0.1.0/modules/Float.hml#L6) (function) | `float -> float` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinFloat.abs` |
| [`Float.ceil`](../../../libraries/Std-v0.1.0/modules/Float.hml#L8) (function) | `float -> int` | `float -> R<int, Float.error>` | [float-int](rules.md#float-int) / [N](checks.md#n) | `BuiltinFloat.ceil` |
| [`Float.floor`](../../../libraries/Std-v0.1.0/modules/Float.hml#L10) (function) | `float -> int` | `float -> R<int, Float.error>` | [float-int](rules.md#float-int) / [N](checks.md#n) | `BuiltinFloat.floor` |
| [`Float.of_int`](../../../libraries/Std-v0.1.0/modules/Float.hml#L12) (function) | `int -> float` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinFloat.of_int` |
| [`Float.sqrt`](../../../libraries/Std-v0.1.0/modules/Float.hml#L14) (function) | `float -> float` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinFloat.sqrt` |
| [`Float.to_string`](../../../libraries/Std-v0.1.0/modules/Float.hml#L16) (function) | `float -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinFloat.to_string` |

## Std.Int32

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Int32.t`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L23) (type) | `opaque type t (representation hidden by signature)` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Int32.min_value`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L25) (value) | `Int32.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.int32_min_value` |
| [`Int32.max_value`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L27) (value) | `Int32.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.int32_max_value` |
| [`Int32.of_int`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L29) (function) | `int -> Int32.t` | `int -> R<Int32.t, Int32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.int32_of_int` |
| [`Int32.checked_of_int`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L31) (function) | `int -> Int32.t Option.option` | `removed; use Int32.of_int` | [numeric-alias](rules.md#numeric-alias) / [N](checks.md#n) | `BuiltinNumeric.int32_checked_of_int` |
| [`Int32.to_int`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L38) (function) | `Int32.t -> int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.int32_to_int` |
| [`Int32.add`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L40) (function) | `Int32.t -> Int32.t -> Int32.t` | `Int32.t -> Int32.t -> R<Int32.t, Int32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.int32_add` |
| [`Int32.checked_add`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L42) (function) | `Int32.t -> Int32.t -> Int32.t Option.option` | `removed; use Int32.add` | [numeric-alias](rules.md#numeric-alias) / [N](checks.md#n) | `BuiltinNumeric.int32_checked_add` |
| [`Int32.wrapping_add`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L49) (function) | `Int32.t -> Int32.t -> Int32.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.int32_wrapping_add` |
| [`Int32.saturating_add`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L51) (function) | `Int32.t -> Int32.t -> Int32.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.int32_saturating_add` |
| [`Int32.sub`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L53) (function) | `Int32.t -> Int32.t -> Int32.t` | `Int32.t -> Int32.t -> R<Int32.t, Int32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.int32_sub` |
| [`Int32.mul`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L55) (function) | `Int32.t -> Int32.t -> Int32.t` | `Int32.t -> Int32.t -> R<Int32.t, Int32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.int32_mul` |
| [`Int32.div`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L57) (function) | `Int32.t -> Int32.t -> Int32.t` | `Int32.t -> Int32.t -> R<Int32.t, Int32Error.error>` | [divide](rules.md#divide) / [N](checks.md#n) | `BuiltinNumeric.int32_div` |
| [`Int32.rem`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L59) (function) | `Int32.t -> Int32.t -> Int32.t` | `Int32.t -> Int32.t -> R<Int32.t, Int32Error.error>` | [divide](rules.md#divide) / [N](checks.md#n) | `BuiltinNumeric.int32_rem` |
| [`Int32.neg`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L61) (function) | `Int32.t -> Int32.t` | `Int32.t -> R<Int32.t, Int32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.int32_neg` |

## Std.Word32

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Word32.t`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L24) (type) | `opaque type t (representation hidden by signature)` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Word32.min_value`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L26) (value) | `Word32.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.word32_min_value` |
| [`Word32.max_value`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L28) (value) | `Word32.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.word32_max_value` |
| [`Word32.of_word`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L30) (function) | `word -> Word32.t` | `word -> R<Word32.t, Word32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.word32_of_word` |
| [`Word32.checked_of_word`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L32) (function) | `word -> Word32.t Option.option` | `removed; use Word32.of_word` | [numeric-alias](rules.md#numeric-alias) / [N](checks.md#n) | `BuiltinNumeric.word32_checked_of_word` |
| [`Word32.of_int`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L39) (function) | `int -> Word32.t` | `int -> R<Word32.t, Word32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.word32_of_int` |
| [`Word32.checked_of_int`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L41) (function) | `int -> Word32.t Option.option` | `removed; use Word32.of_int` | [numeric-alias](rules.md#numeric-alias) / [N](checks.md#n) | `BuiltinNumeric.word32_checked_of_int` |
| [`Word32.to_word`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L48) (function) | `Word32.t -> word` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.word32_to_word` |
| [`Word32.to_int`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L51) (function) | `Word32.t -> int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.word32_to_int` |
| [`Word32.add`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L53) (function) | `Word32.t -> Word32.t -> Word32.t` | `Word32.t -> Word32.t -> R<Word32.t, Word32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.word32_add` |
| [`Word32.checked_add`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L55) (function) | `Word32.t -> Word32.t -> Word32.t Option.option` | `removed; use Word32.add` | [numeric-alias](rules.md#numeric-alias) / [N](checks.md#n) | `BuiltinNumeric.word32_checked_add` |
| [`Word32.saturating_add`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L62) (function) | `Word32.t -> Word32.t -> Word32.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.word32_saturating_add` |
| [`Word32.sub`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L64) (function) | `Word32.t -> Word32.t -> Word32.t` | `Word32.t -> Word32.t -> R<Word32.t, Word32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.word32_sub` |
| [`Word32.mul`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L66) (function) | `Word32.t -> Word32.t -> Word32.t` | `Word32.t -> Word32.t -> R<Word32.t, Word32Error.error>` | [checked-number](rules.md#checked-number) / [N](checks.md#n) | `BuiltinNumeric.word32_mul` |
| [`Word32.div`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L68) (function) | `Word32.t -> Word32.t -> Word32.t` | `Word32.t -> Word32.t -> R<Word32.t, Word32Error.error>` | [divide](rules.md#divide) / [N](checks.md#n) | `BuiltinNumeric.word32_div` |
| [`Word32.rem`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L70) (function) | `Word32.t -> Word32.t -> Word32.t` | `Word32.t -> Word32.t -> R<Word32.t, Word32Error.error>` | [divide](rules.md#divide) / [N](checks.md#n) | `BuiltinNumeric.word32_rem` |

## Std.Float32

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Float32.t`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L15) (type) | `opaque type t (representation hidden by signature)` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Float32.of_float`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L17) (function) | `float -> Float32.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.float32_of_float` |
| [`Float32.to_float`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L19) (function) | `Float32.t -> float` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.float32_to_float` |
| [`Float32.add`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L21) (function) | `Float32.t -> Float32.t -> Float32.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.float32_add` |
| [`Float32.sub`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L23) (function) | `Float32.t -> Float32.t -> Float32.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.float32_sub` |
| [`Float32.mul`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L25) (function) | `Float32.t -> Float32.t -> Float32.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.float32_mul` |
| [`Float32.div`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L27) (function) | `Float32.t -> Float32.t -> Float32.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.float32_div` |
| [`Float32.neg`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L29) (function) | `Float32.t -> Float32.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinNumeric.float32_neg` |
