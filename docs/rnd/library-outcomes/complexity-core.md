# Core and numeric runtime costs

Part of the [runtime complexity model](complexity.md). Read its sizes, additive terms and
[implementation notes](complexity-notes.md) with every row. Unqualified bounds are baseline
costs; proposal targets are not runtime verification. Includes unchanged source-owned exports.

## Std.Char

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Char.of_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Char.hml#L6) (function) | O(1) |
| [`Char.to_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Char.hml#L8) (function) | O(1) |

## Std.Either

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Either.Left`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Either.hml#L3) (constructor) | O(1) |
| [`Either.Right`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Either.hml#L4) (constructor) | O(1) |
| [`Either.map_right`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Either.hml#L6) (function) | O(1) + C |
| [`Either.map_left`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Either.hml#L11) (function) | O(1) + C |
| [`Either.is_left`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Either.hml#L16) (function) | O(1) |
| [`Either.is_right`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Either.hml#L21) (function) | O(1) |
| [`Either.from_left`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Either.hml#L26) (function) | O(1) |
| [`Either.from_right`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Either.hml#L31) (function) | O(1) |

## Std.Float

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Float.abs`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float.hml#L6) (function) | O(1) |
| [`Float.ceil`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float.hml#L8) (function) | O(1) |
| [`Float.floor`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float.hml#L10) (function) | O(1) |
| [`Float.of_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float.hml#L12) (function) | O(1) |
| [`Float.sqrt`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float.hml#L14) (function) | O(1) |
| [`Float.to_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float.hml#L16) (function) | O(1) |

## Std.Float32

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Float32.of_float`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float32.hml#L17) (function) | O(1) |
| [`Float32.to_float`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float32.hml#L19) (function) | O(1) |
| [`Float32.add`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float32.hml#L21) (function) | O(1) |
| [`Float32.sub`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float32.hml#L23) (function) | O(1) |
| [`Float32.mul`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float32.hml#L25) (function) | O(1) |
| [`Float32.div`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float32.hml#L27) (function) | O(1) |
| [`Float32.neg`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Float32.hml#L29) (function) | O(1) |

## Std.Int

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Int.abs`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int.hml#L6) (function) | O(1) |
| [`Int.of_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int.hml#L8) (function) | O(n) |
| [`Int.to_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int.hml#L10) (function) | O(1) |

## Std.Int32

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Int32.min_value`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L25) (value) | O(1) access |
| [`Int32.max_value`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L27) (value) | O(1) access |
| [`Int32.of_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L29) (function) | O(1) |
| [`Int32.checked_of_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L31) (function) | O(1) |
| [`Int32.to_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L38) (function) | O(1) |
| [`Int32.add`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L40) (function) | O(1) |
| [`Int32.checked_add`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L42) (function) | O(1) |
| [`Int32.wrapping_add`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L49) (function) | O(1) |
| [`Int32.saturating_add`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L51) (function) | O(1) |
| [`Int32.sub`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L53) (function) | O(1) |
| [`Int32.mul`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L55) (function) | O(1) |
| [`Int32.div`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L57) (function) | O(1) |
| [`Int32.rem`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L59) (function) | O(1) |
| [`Int32.neg`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Int32.hml#L61) (function) | O(1) |

## Std.List

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`List.InvalidCount`](https://github.com/vectorian-rs/hiko/blob/e9ce9de4190f70c9b9a17791f7d024f3d2abfb20/libraries/Std-v0.1.0/modules/List.hml#L8) (constructor) | O(1) |
| [`List.foldl`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L7) (function) | O(n) + C |
| [`List.reverse`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L12) (function) | O(n) |
| [`List.map`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L15) (function) | O(n) + C |
| [`List.filter`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L26) (function) | O(n) + C |
| [`List.foldr`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L37) (function) | O(n) + C |
| [`List.length`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L39) (function) | O(n) |
| [`List.append`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L49) (function) | O(n₁) |
| [`List.nth`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L51) (function) | B: O(k); P: target O(k), negative O(1) |
| [`List.last`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L56) (function) | O(n) |
| [`List.take`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L63) (function) | B: O(k); P: target O(k), negative O(1) |
| [`List.drop`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L74) (function) | B: O(k); P: target O(k), negative O(1) |
| [`List.zip`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L79) (function) | O(min(n₁,n₂)) |
| [`List.all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L91) (function) | O(k) + C |
| [`List.any`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L96) (function) | O(k) + C |
| [`List.find`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/List.hml#L101) (function) | O(k) + C |

## Std.Option

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Option.None`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Option.hml#L3) (constructor) | O(1) |
| [`Option.Some`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Option.hml#L4) (constructor) | O(1) |
| [`Option.is_some`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Option.hml#L6) (function) | O(1) |
| [`Option.is_none`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Option.hml#L11) (function) | O(1) |
| [`Option.map`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Option.hml#L16) (function) | O(1) + C |
| [`Option.map_option`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Option.hml#L21) (function) | O(1) + C |
| [`Option.with_default`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Option.hml#L23) (function) | O(1) |
| [`Option.get_or`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Option.hml#L28) (function) | O(1) |
| [`Option.or_else`](https://github.com/vectorian-rs/hiko/blob/e9ce9de4190f70c9b9a17791f7d024f3d2abfb20/libraries/Std-v0.1.0/modules/Option.hml#L32) (function) | O(1) + C; fallback called at most once, only for None |
| [`Option.unwrap_or_else`](https://github.com/vectorian-rs/hiko/blob/e9ce9de4190f70c9b9a17791f7d024f3d2abfb20/libraries/Std-v0.1.0/modules/Option.hml#L37) (function) | O(1) + C; fallback called at most once, only for None |
| [`Option.flat_map_option`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Option.hml#L30) (function) | O(1) + C |

## Std.Result

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Result.Ok`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L6) (constructor) | O(1) |
| [`Result.Err`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L7) (constructor) | O(1) |
| [`Result.map`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L12) (function) | O(1) + C |
| [`Result.map_err`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L18) (function) | O(1) + C |
| [`Result.bind`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L26) (function) | O(1) + C |
| [`Result.compose`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L32) (function) | O(1) + C |
| [`Result.flatten`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L35) (function) | O(1) |
| [`Result.fold`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L43) (function) | O(1) + C |
| [`Result.or_else`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L51) (function) | O(1) + C |
| [`Result.tee`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L59) (function) | O(1) + C |
| [`Result.tee_err`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L70) (function) | O(1) + C |
| [`Result.map2`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L83) (function) | O(1) + C |
| [`Result.both`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L90) (function) | O(1) |
| [`Result.fanout`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L93) (function) | O(1) + C |
| [`Result.traverse`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L96) (function) | O(k) + C |
| [`Result.all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L114) (function) | O(k) |
| [`Result.sequence`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L117) (function) | O(k) |
| [`Result.validate2`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L122) (function) | O(1) + C |
| [`Result.validate_both`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L130) (function) | O(1) |
| [`Result.validate_fanout`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L133) (function) | O(1) + C |
| [`Result.validate_traverse`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L137) (function) | O(n) + C |
| [`Result.validate_all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L161) (function) | O(n) |
| [`Result.apply`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L174) (function) | O(1 + e) + C |
| [`Result.lift2`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L190) (function) | O(1 + e) + C |
| [`Result.lift3`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L193) (function) | O(1 + e) + C |
| [`Result.lift4`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L196) (function) | O(1 + e) + C |
| [`Result.and_then`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L201) (function) | O(1) + C |
| [`Result.is_ok`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L204) (function) | O(1) |
| [`Result.is_err`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L207) (function) | O(1) |
| [`Result.unwrap_or`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L210) (function) | O(1) |
| [`Result.unwrap_or_else`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L213) (function) | O(1) + C |
| [`Result.either`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L216) (function) | O(1) + C |
| [`Result.ignore`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Result.hml#L219) (function) | O(1) |

## Std.Word

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Word.of_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word.hml#L6) (function) | O(1) |
| [`Word.to_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word.hml#L8) (function) | O(1) |
| [`Word.of_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word.hml#L10) (function) | O(n) |
| [`Word.to_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word.hml#L12) (function) | O(1) |

## Std.Word32

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Word32.min_value`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L26) (value) | O(1) access |
| [`Word32.max_value`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L28) (value) | O(1) access |
| [`Word32.of_word`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L30) (function) | O(1) |
| [`Word32.checked_of_word`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L32) (function) | O(1) |
| [`Word32.of_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L39) (function) | O(1) |
| [`Word32.checked_of_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L41) (function) | O(1) |
| [`Word32.to_word`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L48) (function) | O(1) |
| [`Word32.to_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L51) (function) | O(1) |
| [`Word32.add`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L53) (function) | O(1) |
| [`Word32.checked_add`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L55) (function) | O(1) |
| [`Word32.saturating_add`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L62) (function) | O(1) |
| [`Word32.sub`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L64) (function) | O(1) |
| [`Word32.mul`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L66) (function) | O(1) |
| [`Word32.div`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L68) (function) | O(1) |
| [`Word32.rem`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Word32.hml#L70) (function) | O(1) |
