# core outcome matrix

**Proposal, not implemented.** See [scope and notation](index.md),
[rules](rules.md), [native boundaries](boundaries.md) and [checks](checks.md).
Baseline: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`.

## Std.List

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`List.foldl`](../../../libraries/Std-v0.1.0/modules/List.hml#L7) (function) | `('a * 'b -> 'a) -> 'a -> 'b list -> 'a` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`List.reverse`](../../../libraries/Std-v0.1.0/modules/List.hml#L12) (function) | `'a list -> 'a list` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`List.map`](../../../libraries/Std-v0.1.0/modules/List.hml#L15) (function) | `('a -> 'b) -> 'a list -> 'b list` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`List.filter`](../../../libraries/Std-v0.1.0/modules/List.hml#L26) (function) | `('a -> bool) -> 'a list -> 'a list` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`List.foldr`](../../../libraries/Std-v0.1.0/modules/List.hml#L37) (function) | `('a * 'b -> 'b) -> 'b -> 'a list -> 'b` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`List.length`](../../../libraries/Std-v0.1.0/modules/List.hml#L39) (function) | `'a list -> int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`List.append`](../../../libraries/Std-v0.1.0/modules/List.hml#L49) (function) | `'a list -> 'a list -> 'a list` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`List.nth`](../../../libraries/Std-v0.1.0/modules/List.hml#L51) (function) | `'a list -> int -> 'a` | `'a list -> int -> O<'a>` | [lookup](rules.md#lookup) / [L](checks.md#l) | `BuiltinSystemPanic.panic` |
| [`List.last`](../../../libraries/Std-v0.1.0/modules/List.hml#L56) (function) | `'a list -> 'a` | `'a list -> O<'a>` | [lookup](rules.md#lookup) / [L](checks.md#l) | `BuiltinSystemPanic.panic` |
| [`List.take`](../../../libraries/Std-v0.1.0/modules/List.hml#L63) (function) | `int -> 'a list -> 'a list` | `int -> 'a list -> R<'a list, List.error>` | [count](rules.md#count) / [L](checks.md#l) | — |
| [`List.drop`](../../../libraries/Std-v0.1.0/modules/List.hml#L74) (function) | `int -> 'a list -> 'a list` | `int -> 'a list -> R<'a list, List.error>` | [count](rules.md#count) / [L](checks.md#l) | — |
| [`List.zip`](../../../libraries/Std-v0.1.0/modules/List.hml#L79) (function) | `'a list -> 'b list -> ('a * 'b) list` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`List.all`](../../../libraries/Std-v0.1.0/modules/List.hml#L91) (function) | `('a -> bool) -> 'a list -> bool` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`List.any`](../../../libraries/Std-v0.1.0/modules/List.hml#L96) (function) | `('a -> bool) -> 'a list -> bool` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`List.find`](../../../libraries/Std-v0.1.0/modules/List.hml#L101) (function) | `('a -> bool) -> 'a list -> 'a` | `('a -> bool) -> 'a list -> O<'a>` | [lookup](rules.md#lookup) / [L](checks.md#l) | `BuiltinSystemPanic.panic` |

## Std.Option

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Option.option`](../../../libraries/Std-v0.1.0/modules/Option.hml#L2) (datatype) | `datatype 'a option = None \| Some of 'a` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Option.None`](../../../libraries/Std-v0.1.0/modules/Option.hml#L3) (constructor) | `'a Option.option` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Option.Some`](../../../libraries/Std-v0.1.0/modules/Option.hml#L4) (constructor) | `'a -> 'a Option.option` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Option.is_some`](../../../libraries/Std-v0.1.0/modules/Option.hml#L6) (function) | `'a Option.option -> bool` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Option.is_none`](../../../libraries/Std-v0.1.0/modules/Option.hml#L11) (function) | `'a Option.option -> bool` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Option.map`](../../../libraries/Std-v0.1.0/modules/Option.hml#L16) (function) | `('a -> 'b) -> 'a Option.option -> 'b Option.option` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Option.map_option`](../../../libraries/Std-v0.1.0/modules/Option.hml#L21) (function) | `('a -> 'b) -> 'a Option.option -> 'b Option.option` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Option.with_default`](../../../libraries/Std-v0.1.0/modules/Option.hml#L23) (function) | `'a -> 'a Option.option -> 'a` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Option.get_or`](../../../libraries/Std-v0.1.0/modules/Option.hml#L28) (function) | `'a Option.option -> 'a -> 'a` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Option.flat_map_option`](../../../libraries/Std-v0.1.0/modules/Option.hml#L30) (function) | `('a -> 'b Option.option) -> 'a Option.option -> 'b Option.option` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |

## Std.Either

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Either.either`](../../../libraries/Std-v0.1.0/modules/Either.hml#L2) (datatype) | `datatype ('a, 'b) either = Left of 'a \| Right of 'b` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Either.Left`](../../../libraries/Std-v0.1.0/modules/Either.hml#L3) (constructor) | `'a -> ('a, 'b) Either.either` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Either.Right`](../../../libraries/Std-v0.1.0/modules/Either.hml#L4) (constructor) | `'a -> ('b, 'a) Either.either` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Either.map_right`](../../../libraries/Std-v0.1.0/modules/Either.hml#L6) (function) | `('a -> 'b) -> ('c, 'a) Either.either -> ('c, 'b) Either.either` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Either.map_left`](../../../libraries/Std-v0.1.0/modules/Either.hml#L11) (function) | `('a -> 'b) -> ('a, 'c) Either.either -> ('b, 'c) Either.either` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Either.is_left`](../../../libraries/Std-v0.1.0/modules/Either.hml#L16) (function) | `('a, 'b) Either.either -> bool` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Either.is_right`](../../../libraries/Std-v0.1.0/modules/Either.hml#L21) (function) | `('a, 'b) Either.either -> bool` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Either.from_left`](../../../libraries/Std-v0.1.0/modules/Either.hml#L26) (function) | `'a -> ('a, 'b) Either.either -> 'a` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Either.from_right`](../../../libraries/Std-v0.1.0/modules/Either.hml#L31) (function) | `'a -> ('b, 'a) Either.either -> 'a` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |

## Std.Result

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Result.result`](../../../libraries/Std-v0.1.0/modules/Result.hml#L5) (datatype) | `datatype ('a, 'e) result = Ok of 'a \| Err of 'e` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Result.Ok`](../../../libraries/Std-v0.1.0/modules/Result.hml#L6) (constructor) | `'a -> ('a, 'b) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.Err`](../../../libraries/Std-v0.1.0/modules/Result.hml#L7) (constructor) | `'a -> ('b, 'a) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.map`](../../../libraries/Std-v0.1.0/modules/Result.hml#L12) (function) | `('a -> 'b) -> ('a, 'c) Result.result -> ('b, 'c) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.map_err`](../../../libraries/Std-v0.1.0/modules/Result.hml#L18) (function) | `('a -> 'b) -> ('c, 'a) Result.result -> ('c, 'b) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.bind`](../../../libraries/Std-v0.1.0/modules/Result.hml#L26) (function) | `('a -> ('b, 'c) Result.result) -> ('a, 'c) Result.result -> ('b, 'c) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.compose`](../../../libraries/Std-v0.1.0/modules/Result.hml#L32) (function) | `('a -> ('b, 'c) Result.result) -> ('b -> ('d, 'c) Result.result) -> 'a -> ('d, 'c) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.flatten`](../../../libraries/Std-v0.1.0/modules/Result.hml#L35) (function) | `(('a, 'b) Result.result, 'b) Result.result -> ('a, 'b) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.fold`](../../../libraries/Std-v0.1.0/modules/Result.hml#L43) (function) | `('a -> 'b) -> ('c -> 'b) -> ('a, 'c) Result.result -> 'b` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.or_else`](../../../libraries/Std-v0.1.0/modules/Result.hml#L51) (function) | `('a -> ('b, 'c) Result.result) -> ('b, 'a) Result.result -> ('b, 'c) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.tee`](../../../libraries/Std-v0.1.0/modules/Result.hml#L59) (function) | `('a -> 'b) -> ('a, 'c) Result.result -> ('a, 'c) Result.result` | `('a -> unit) -> R<'a, 'e> -> R<'a, 'e>` | [tap](rules.md#tap) / [T](checks.md#t) | — |
| [`Result.tee_err`](../../../libraries/Std-v0.1.0/modules/Result.hml#L70) (function) | `('a -> 'b) -> ('c, 'a) Result.result -> ('c, 'a) Result.result` | `('e -> unit) -> R<'a, 'e> -> R<'a, 'e>` | [tap](rules.md#tap) / [T](checks.md#t) | — |
| [`Result.map2`](../../../libraries/Std-v0.1.0/modules/Result.hml#L83) (function) | `('a -> 'b -> 'c) -> ('a, 'd) Result.result -> ('b, 'd) Result.result -> ('c, 'd) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.both`](../../../libraries/Std-v0.1.0/modules/Result.hml#L90) (function) | `('a, 'b) Result.result -> ('c, 'b) Result.result -> ('a * 'c, 'b) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.fanout`](../../../libraries/Std-v0.1.0/modules/Result.hml#L93) (function) | `('a -> ('b, 'c) Result.result) -> ('a -> ('d, 'c) Result.result) -> 'a -> ('b * 'd, 'c) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.traverse`](../../../libraries/Std-v0.1.0/modules/Result.hml#L96) (function) | `('a -> ('b, 'c) Result.result) -> 'a list -> ('b list, 'c) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.all`](../../../libraries/Std-v0.1.0/modules/Result.hml#L114) (function) | `(('a, 'b) Result.result) list -> ('a list, 'b) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.sequence`](../../../libraries/Std-v0.1.0/modules/Result.hml#L117) (function) | `(('a, 'b) Result.result) list -> ('a list, 'b) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.validate2`](../../../libraries/Std-v0.1.0/modules/Result.hml#L122) (function) | `('a -> 'b -> 'c) -> ('a, 'd) Result.result -> ('b, 'd) Result.result -> ('c, 'd list) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.validate_both`](../../../libraries/Std-v0.1.0/modules/Result.hml#L130) (function) | `('a, 'b) Result.result -> ('c, 'b) Result.result -> ('a * 'c, 'b list) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.validate_fanout`](../../../libraries/Std-v0.1.0/modules/Result.hml#L133) (function) | `('a -> ('b, 'c) Result.result) -> ('a -> ('d, 'c) Result.result) -> 'a -> ('b * 'd, 'c list) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.validate_traverse`](../../../libraries/Std-v0.1.0/modules/Result.hml#L137) (function) | `('a -> ('b, 'c) Result.result) -> 'a list -> ('b list, 'c list) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.validate_all`](../../../libraries/Std-v0.1.0/modules/Result.hml#L161) (function) | `(('a, 'b) Result.result) list -> ('a list, 'b list) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.apply`](../../../libraries/Std-v0.1.0/modules/Result.hml#L174) (function) | `('a -> 'b, 'c list) Result.result -> ('a, 'c list) Result.result -> ('b, 'c list) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.lift2`](../../../libraries/Std-v0.1.0/modules/Result.hml#L190) (function) | `('a -> 'b -> 'c) -> ('a, 'd list) Result.result -> ('b, 'd list) Result.result -> ('c, 'd list) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.lift3`](../../../libraries/Std-v0.1.0/modules/Result.hml#L193) (function) | `('a -> 'b -> 'c -> 'd) -> ('a, 'e list) Result.result -> ('b, 'e list) Result.result -> ('c, 'e list) Result.result -> ('d, 'e list) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.lift4`](../../../libraries/Std-v0.1.0/modules/Result.hml#L196) (function) | `('a -> 'b -> 'c -> 'd -> 'e) -> ('a, 'f list) Result.result -> ('b, 'f list) Result.result -> ('c, 'f list) Result.result -> ('d, 'f list) Result.result -> ('e, 'f list) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.and_then`](../../../libraries/Std-v0.1.0/modules/Result.hml#L201) (function) | `('a -> ('b, 'c) Result.result) -> ('a, 'c) Result.result -> ('b, 'c) Result.result` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.is_ok`](../../../libraries/Std-v0.1.0/modules/Result.hml#L204) (function) | `('a, 'b) Result.result -> bool` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.is_err`](../../../libraries/Std-v0.1.0/modules/Result.hml#L207) (function) | `('a, 'b) Result.result -> bool` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.unwrap_or`](../../../libraries/Std-v0.1.0/modules/Result.hml#L210) (function) | `'a -> ('a, 'b) Result.result -> 'a` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.unwrap_or_else`](../../../libraries/Std-v0.1.0/modules/Result.hml#L213) (function) | `('a -> 'b) -> ('b, 'a) Result.result -> 'b` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.either`](../../../libraries/Std-v0.1.0/modules/Result.hml#L216) (function) | `('a -> 'b) -> ('c -> 'b) -> ('a, 'c) Result.result -> 'b` | `same` | [existing](rules.md#existing) / [T](checks.md#t) | — |
| [`Result.ignore`](../../../libraries/Std-v0.1.0/modules/Result.hml#L219) (function) | `'a -> unit` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
