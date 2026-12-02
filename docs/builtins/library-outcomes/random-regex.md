# random / regex outcome matrix

**Proposal, not implemented.** See [scope and notation](index.md),
[rules](rules.md), [native boundaries](boundaries.md) and [checks](checks.md).
Baseline: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`.

## Std.Random

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Random.t`](../../../libraries/Std-v0.1.0/modules/Random.hml#L12) (type) | `opaque type t (representation hidden by signature)` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Random.entropy`](../../../libraries/Std-v0.1.0/modules/Random.hml#L14) (function) | `int -> bytes` | `int -> R<bytes, RandomError.error>` | [entropy](rules-effects.md#entropy) / [G](checks.md#g) | `BuiltinRandom.random_bytes` |
| [`Random.seed`](../../../libraries/Std-v0.1.0/modules/Random.hml#L16) (function) | `bytes -> Random.t` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinRandom.seed` |
| [`Random.bytes`](../../../libraries/Std-v0.1.0/modules/Random.hml#L18) (function) | `int -> Random.t -> bytes * Random.t` | `int -> Random.t -> R<bytes * Random.t, RandomError.error>` | [random](rules-effects.md#random) / [G](checks.md#g) | `BuiltinRandom.bytes` |
| [`Random.int_between`](../../../libraries/Std-v0.1.0/modules/Random.hml#L20) (function) | `int -> Random.t -> int * Random.t` | `int -> Random.t -> R<int * Random.t, RandomError.error>` | [random](rules-effects.md#random) / [G](checks.md#g) | `BuiltinRandom.int` |

## Std.Regex

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Regex.matches`](../../../libraries/Std-v0.1.0/modules/Regex.hml#L9) (function) | `string -> string -> bool` | `string -> string -> R<bool, Regex.error>` | [regex](rules-effects.md#regex) / [G](checks.md#g) | `BuiltinRegex.match` |
| [`Regex.replace`](../../../libraries/Std-v0.1.0/modules/Regex.hml#L11) (function) | `string -> string -> string -> string` | `string -> string -> string -> R<string, Regex.error>` | [regex](rules-effects.md#regex) / [G](checks.md#g) | `BuiltinRegex.replace` |
