# Core and numeric runtime costs

Part of the [runtime complexity model](complexity.md). Read its sizes, additive terms and
[implementation notes](complexity-notes.md) with every row. Unqualified bounds are baseline
costs; proposal targets are not runtime verification. Includes unchanged source-owned exports.

## Std.Char

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Char.of_int`](../../../libraries/Std-v0.1.0/modules/Char.hml#L6) (function) | O(1) |
| [`Char.to_int`](../../../libraries/Std-v0.1.0/modules/Char.hml#L8) (function) | O(1) |

## Std.Either

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Either.Left`](../../../libraries/Std-v0.1.0/modules/Either.hml#L3) (constructor) | O(1) |
| [`Either.Right`](../../../libraries/Std-v0.1.0/modules/Either.hml#L4) (constructor) | O(1) |
| [`Either.map_right`](../../../libraries/Std-v0.1.0/modules/Either.hml#L6) (function) | O(1) + C |
| [`Either.map_left`](../../../libraries/Std-v0.1.0/modules/Either.hml#L11) (function) | O(1) + C |
| [`Either.is_left`](../../../libraries/Std-v0.1.0/modules/Either.hml#L16) (function) | O(1) |
| [`Either.is_right`](../../../libraries/Std-v0.1.0/modules/Either.hml#L21) (function) | O(1) |
| [`Either.from_left`](../../../libraries/Std-v0.1.0/modules/Either.hml#L26) (function) | O(1) |
| [`Either.from_right`](../../../libraries/Std-v0.1.0/modules/Either.hml#L31) (function) | O(1) |

## Std.Float

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Float.abs`](../../../libraries/Std-v0.1.0/modules/Float.hml#L6) (function) | O(1) |
| [`Float.ceil`](../../../libraries/Std-v0.1.0/modules/Float.hml#L8) (function) | O(1) |
| [`Float.floor`](../../../libraries/Std-v0.1.0/modules/Float.hml#L10) (function) | O(1) |
| [`Float.of_int`](../../../libraries/Std-v0.1.0/modules/Float.hml#L12) (function) | O(1) |
| [`Float.sqrt`](../../../libraries/Std-v0.1.0/modules/Float.hml#L14) (function) | O(1) |
| [`Float.to_string`](../../../libraries/Std-v0.1.0/modules/Float.hml#L16) (function) | O(1) |

## Std.Float32

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Float32.of_float`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L17) (function) | O(1) |
| [`Float32.to_float`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L19) (function) | O(1) |
| [`Float32.add`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L21) (function) | O(1) |
| [`Float32.sub`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L23) (function) | O(1) |
| [`Float32.mul`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L25) (function) | O(1) |
| [`Float32.div`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L27) (function) | O(1) |
| [`Float32.neg`](../../../libraries/Std-v0.1.0/modules/Float32.hml#L29) (function) | O(1) |

## Std.Int

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Int.abs`](../../../libraries/Std-v0.1.0/modules/Int.hml#L6) (function) | O(1) |
| [`Int.of_string`](../../../libraries/Std-v0.1.0/modules/Int.hml#L8) (function) | O(n) |
| [`Int.to_string`](../../../libraries/Std-v0.1.0/modules/Int.hml#L10) (function) | O(1) |

## Std.Int32

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Int32.min_value`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L25) (value) | O(1) access |
| [`Int32.max_value`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L27) (value) | O(1) access |
| [`Int32.of_int`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L29) (function) | O(1) |
| [`Int32.checked_of_int`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L31) (function) | O(1) |
| [`Int32.to_int`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L38) (function) | O(1) |
| [`Int32.add`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L40) (function) | O(1) |
| [`Int32.checked_add`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L42) (function) | O(1) |
| [`Int32.wrapping_add`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L49) (function) | O(1) |
| [`Int32.saturating_add`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L51) (function) | O(1) |
| [`Int32.sub`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L53) (function) | O(1) |
| [`Int32.mul`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L55) (function) | O(1) |
| [`Int32.div`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L57) (function) | O(1) |
| [`Int32.rem`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L59) (function) | O(1) |
| [`Int32.neg`](../../../libraries/Std-v0.1.0/modules/Int32.hml#L61) (function) | O(1) |

## Std.List

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`List.InvalidCount`](../../../libraries/Std-v0.1.0/modules/List.hml#L8) (constructor) | O(1) |
| [`List.foldl`](../../../libraries/Std-v0.1.0/modules/List.hml#L10) (function) | O(n) + C |
| [`List.reverse`](../../../libraries/Std-v0.1.0/modules/List.hml#L15) (function) | O(n) |
| [`List.map`](../../../libraries/Std-v0.1.0/modules/List.hml#L18) (function) | O(n) + C |
| [`List.filter`](../../../libraries/Std-v0.1.0/modules/List.hml#L29) (function) | O(n) + C |
| [`List.foldr`](../../../libraries/Std-v0.1.0/modules/List.hml#L40) (function) | O(n) + C |
| [`List.length`](../../../libraries/Std-v0.1.0/modules/List.hml#L42) (function) | O(n) |
| [`List.append`](../../../libraries/Std-v0.1.0/modules/List.hml#L52) (function) | O(n₁) |
| [`List.nth`](../../../libraries/Std-v0.1.0/modules/List.hml#L55) (function) | B: O(k); P: target O(k), negative O(1) |
| [`List.last`](../../../libraries/Std-v0.1.0/modules/List.hml#L61) (function) | O(n) |
| [`List.take`](../../../libraries/Std-v0.1.0/modules/List.hml#L68) (function) | B: O(k); P: target O(k), negative O(1) |
| [`List.drop`](../../../libraries/Std-v0.1.0/modules/List.hml#L81) (function) | B: O(k); P: target O(k), negative O(1) |
| [`List.zip`](../../../libraries/Std-v0.1.0/modules/List.hml#L89) (function) | O(min(n₁,n₂)) |
| [`List.all`](../../../libraries/Std-v0.1.0/modules/List.hml#L101) (function) | O(k) + C |
| [`List.any`](../../../libraries/Std-v0.1.0/modules/List.hml#L106) (function) | O(k) + C |
| [`List.find`](../../../libraries/Std-v0.1.0/modules/List.hml#L112) (function) | O(k) + C |

## Std.Option

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Option.None`](../../../libraries/Std-v0.1.0/modules/Option.hml#L3) (constructor) | O(1) |
| [`Option.Some`](../../../libraries/Std-v0.1.0/modules/Option.hml#L4) (constructor) | O(1) |
| [`Option.is_some`](../../../libraries/Std-v0.1.0/modules/Option.hml#L6) (function) | O(1) |
| [`Option.is_none`](../../../libraries/Std-v0.1.0/modules/Option.hml#L11) (function) | O(1) |
| [`Option.map`](../../../libraries/Std-v0.1.0/modules/Option.hml#L16) (function) | O(1) + C |
| [`Option.map_option`](../../../libraries/Std-v0.1.0/modules/Option.hml#L21) (function) | O(1) + C |
| [`Option.with_default`](../../../libraries/Std-v0.1.0/modules/Option.hml#L23) (function) | O(1) |
| [`Option.get_or`](../../../libraries/Std-v0.1.0/modules/Option.hml#L29) (function) | O(1) |
| [`Option.or_else`](../../../libraries/Std-v0.1.0/modules/Option.hml#L32) (function) | O(1) + C; fallback called at most once, only for None |
| [`Option.unwrap_or_else`](../../../libraries/Std-v0.1.0/modules/Option.hml#L37) (function) | O(1) + C; fallback called at most once, only for None |
| [`Option.flat_map_option`](../../../libraries/Std-v0.1.0/modules/Option.hml#L42) (function) | O(1) + C |

## Std.Result

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Result.Ok`](../../../libraries/Std-v0.1.0/modules/Result.hml#L6) (constructor) | O(1) |
| [`Result.Err`](../../../libraries/Std-v0.1.0/modules/Result.hml#L7) (constructor) | O(1) |
| [`Result.map`](../../../libraries/Std-v0.1.0/modules/Result.hml#L12) (function) | O(1) + C |
| [`Result.map_err`](../../../libraries/Std-v0.1.0/modules/Result.hml#L18) (function) | O(1) + C |
| [`Result.bind`](../../../libraries/Std-v0.1.0/modules/Result.hml#L26) (function) | O(1) + C |
| [`Result.compose`](../../../libraries/Std-v0.1.0/modules/Result.hml#L32) (function) | O(1) + C |
| [`Result.flatten`](../../../libraries/Std-v0.1.0/modules/Result.hml#L35) (function) | O(1) |
| [`Result.fold`](../../../libraries/Std-v0.1.0/modules/Result.hml#L43) (function) | O(1) + C |
| [`Result.or_else`](../../../libraries/Std-v0.1.0/modules/Result.hml#L51) (function) | O(1) + C |
| [`Result.tee`](../../../libraries/Std-v0.1.0/modules/Result.hml#L59) (function) | O(1) + C |
| [`Result.tee_err`](../../../libraries/Std-v0.1.0/modules/Result.hml#L70) (function) | O(1) + C |
| [`Result.map2`](../../../libraries/Std-v0.1.0/modules/Result.hml#L83) (function) | O(1) + C |
| [`Result.both`](../../../libraries/Std-v0.1.0/modules/Result.hml#L90) (function) | O(1) |
| [`Result.fanout`](../../../libraries/Std-v0.1.0/modules/Result.hml#L93) (function) | O(1) + C |
| [`Result.traverse`](../../../libraries/Std-v0.1.0/modules/Result.hml#L96) (function) | O(k) + C |
| [`Result.all`](../../../libraries/Std-v0.1.0/modules/Result.hml#L114) (function) | O(k) |
| [`Result.sequence`](../../../libraries/Std-v0.1.0/modules/Result.hml#L117) (function) | O(k) |
| [`Result.validate2`](../../../libraries/Std-v0.1.0/modules/Result.hml#L122) (function) | O(1) + C |
| [`Result.validate_both`](../../../libraries/Std-v0.1.0/modules/Result.hml#L130) (function) | O(1) |
| [`Result.validate_fanout`](../../../libraries/Std-v0.1.0/modules/Result.hml#L133) (function) | O(1) + C |
| [`Result.validate_traverse`](../../../libraries/Std-v0.1.0/modules/Result.hml#L137) (function) | O(n) + C |
| [`Result.validate_all`](../../../libraries/Std-v0.1.0/modules/Result.hml#L161) (function) | O(n) |
| [`Result.apply`](../../../libraries/Std-v0.1.0/modules/Result.hml#L174) (function) | O(1 + e) + C |
| [`Result.lift2`](../../../libraries/Std-v0.1.0/modules/Result.hml#L190) (function) | O(1 + e) + C |
| [`Result.lift3`](../../../libraries/Std-v0.1.0/modules/Result.hml#L193) (function) | O(1 + e) + C |
| [`Result.lift4`](../../../libraries/Std-v0.1.0/modules/Result.hml#L196) (function) | O(1 + e) + C |
| [`Result.and_then`](../../../libraries/Std-v0.1.0/modules/Result.hml#L201) (function) | O(1) + C |
| [`Result.is_ok`](../../../libraries/Std-v0.1.0/modules/Result.hml#L204) (function) | O(1) |
| [`Result.is_err`](../../../libraries/Std-v0.1.0/modules/Result.hml#L207) (function) | O(1) |
| [`Result.unwrap_or`](../../../libraries/Std-v0.1.0/modules/Result.hml#L210) (function) | O(1) |
| [`Result.unwrap_or_else`](../../../libraries/Std-v0.1.0/modules/Result.hml#L213) (function) | O(1) + C |
| [`Result.either`](../../../libraries/Std-v0.1.0/modules/Result.hml#L216) (function) | O(1) + C |
| [`Result.ignore`](../../../libraries/Std-v0.1.0/modules/Result.hml#L219) (function) | O(1) |

## Std.Word

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Word.of_int`](../../../libraries/Std-v0.1.0/modules/Word.hml#L6) (function) | O(1) |
| [`Word.to_int`](../../../libraries/Std-v0.1.0/modules/Word.hml#L8) (function) | O(1) |
| [`Word.of_string`](../../../libraries/Std-v0.1.0/modules/Word.hml#L10) (function) | O(n) |
| [`Word.to_string`](../../../libraries/Std-v0.1.0/modules/Word.hml#L12) (function) | O(1) |

## Std.Word32

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Word32.min_value`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L26) (value) | O(1) access |
| [`Word32.max_value`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L28) (value) | O(1) access |
| [`Word32.of_word`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L30) (function) | O(1) |
| [`Word32.checked_of_word`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L32) (function) | O(1) |
| [`Word32.of_int`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L39) (function) | O(1) |
| [`Word32.checked_of_int`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L41) (function) | O(1) |
| [`Word32.to_word`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L48) (function) | O(1) |
| [`Word32.to_int`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L51) (function) | O(1) |
| [`Word32.add`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L53) (function) | O(1) |
| [`Word32.checked_add`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L55) (function) | O(1) |
| [`Word32.saturating_add`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L62) (function) | O(1) |
| [`Word32.sub`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L64) (function) | O(1) |
| [`Word32.mul`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L66) (function) | O(1) |
| [`Word32.div`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L68) (function) | O(1) |
| [`Word32.rem`](../../../libraries/Std-v0.1.0/modules/Word32.hml#L70) (function) | O(1) |
