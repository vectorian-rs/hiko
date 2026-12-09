# Natural and Positive in Std

**Proposal only; no code change.** Scope and timing are settled in the next plan revision of
[#280](https://github.com/vectorian-rs/hiko/issues/280), and implementation needs Gate 1 on that
revision.

## Goal

Std signatures should make negative counts, sizes and indices, and non-positive bounds,
unrepresentable. An `Int` from outside the program or from a subtraction is checked once, where it
becomes a `Natural`. After that, no Std function checks a sign or reports a sign error.

This moves the check to the edge; it does not remove it. Relations between values, such as an
index below a length, stay run-time outcomes (see [Not covered](#not-covered)).

## Today

At `main` `5ed96e6`, Std handles a negative or zero argument in one of four ways:

| Function | Signature | Bad sign |
| --- | --- | --- |
| `List.nth` | `Int -> List(a) -> Option(a)` | `None` |
| `List.take`, `List.drop` | `Int -> List(a) -> Result(List(a), List.Error)` | `Err (InvalidCount n)` |
| `String.substring` | `Int -> Int -> String -> String` | script stops |
| `Bytes.get` | `Int -> Bytes -> Int` | script stops |
| `Bytes.slice` | `Int -> Int -> Bytes -> Bytes` | script stops |
| `Random.entropy` | `Int -> Bytes` | script stops |
| `Random.bytes` | `Int -> Random.T -> Bytes * Random.T` | script stops |
| `Random.int_between` | `Int -> Random.T -> Int * Random.T` | script stops on a bound ≤ 0 |
| `Time.from_ms`, `Time.from_s` | `Int -> Time.Duration` | script stops |
| `Format.pad_left`, `Format.pad_right` | `Int -> String -> String` | a negative width is treated as 0 |

`List.length`, `String.length`, `String.byte_length`, `Bytes.length` and `Json.length` return
counts as `Int`. The [#272 proposal](library-outcomes/index.md) turns the stops into typed errors
(`InvalidCount`, `InvalidRange`, `InvalidBound`, `NegativeDuration`). This note instead removes
the cases where those errors come from a bad sign.

## Design

Add two sealed Std modules, following `Std.Random`, which already seals `Random.T` with `:>`. No
language change is needed.

```sml
import Std.Natural (type Natural)
import Std.Positive (type Positive)

Natural.of_int  : Int -> Option(Natural)
Natural.to_int  : Natural -> Int
Natural.zero    : Natural
Natural.one     : Natural
Natural.add     : Natural -> Natural -> Natural
Natural.mul     : Natural -> Natural -> Natural
Natural.sub     : Natural -> Natural -> Option(Natural)  (* None below zero *)

Positive.of_int     : Int -> Option(Positive)
Positive.to_natural : Positive -> Natural
Positive.to_int     : Positive -> Int
Positive.one        : Positive
Positive.add        : Positive -> Positive -> Positive
Positive.mul        : Positive -> Positive -> Positive
```

`add` and `mul` stop on overflow, as `Int` arithmetic does. Subtraction can leave the type, so
`sub` returns an `Option`.

| Function | Proposed signature | Change |
| --- | --- | --- |
| `List.length`, `String.length`, `String.byte_length`, `Bytes.length`, `Json.length` | `... -> Natural` | none; counts become `Natural` at the source |
| `List.nth` | `Natural -> List(a) -> Option(a)` | `None` only means past the end |
| `List.take`, `List.drop` | `Natural -> List(a) -> List(a)` | the `Result` and `List.Error` go away |
| `String.substring` | `Natural -> Natural -> String -> ...` | no sign stop; past-the-end follows #272 |
| `Bytes.get` | `Natural -> Bytes -> ...` | no sign stop |
| `Bytes.slice` | `Natural -> Natural -> Bytes -> ...` | no sign stop |
| `Random.entropy`, `Random.bytes` | `Natural -> ...` | no sign stop; drops #272's `InvalidCount` |
| `Random.int_between` | `Positive -> Random.T -> Natural * Random.T` | no bound stop; drops #272's `InvalidBound` |
| `Time.from_ms`, `Time.from_s` | `Natural -> Time.Duration` | drops #272's `NegativeDuration` |
| `Format.pad_left`, `Format.pad_right` | `Natural -> String -> String` | no more negative-as-zero case |

Today `Time.Duration` is `datatype Duration = Dur of Int`, so any script can build a negative
duration. `Dur of Natural` makes that impossible, even before #272 seals the constructor.

At run time a `Natural` is an `Int` (see [Cost](#cost)), so natives still receive `Int`s. They
keep their sign checks, but a negative value now means a bug in Std. It stays a script stop and
never becomes a typed error.

## Cost

Measured at `5ed96e6` with `hiko disasm --calls` and `hiko disasm`. The probe seals
`type T = Int` with `:>` and compares `Natural.add i one` with `i + 1`:

- **Storage:** a `Natural.T` is the `Int` itself, and no `MakeData` creates it. The only allocation
  in `of_int` is the option wrapper.
- **Arithmetic:** `Natural.add` costs one direct call. `step_nat` makes it with
  `TailCallDirect path=direct-flat argc=2`, and the callee's body is
  `GetLocal0 GetLocal1 AddInt Return`. The `Int` expression `i + 1` compiles to a single inline
  `AddInt`.
- **Conversion back:** `Natural.to_int` is one direct call to an identity function.

Timings are unmeasured.

## Not covered

- **Relations between values.** An index below a length, or `start + length` within a size, is
  not a sign question. `List.nth`, `Bytes.get`, `Bytes.slice` and `String.substring` keep a
  past-the-end outcome. To make those states unrepresentable, Std needs APIs without indices
  (folds, iteration, slices that carry their own bounds), which need a note of their own.
- **Core operators.** `+ - * / mod` stay closed over `Int`, `Float` and `Word`
  ([numerics](../language/numerics.md)). Division by zero still stops the script.
- **Constants.** `Natural.of_int 3` returns an `Option` even though 3 cannot be negative. Only
  `zero` and `one` come without one. A literal syntax for naturals would be a language change.
- **Values from outside.** Parsed numbers, JSON, exit codes and configured durations arrive as
  `Int` and are converted at the edge. That conversion is the intended check.

## Language-level subtypes

Ada-style subtypes, where `Natural` is `Int` plus a range check, would keep `+` working on
naturals. They are deferred for two reasons:

- annotations would gain run-time meaning;
- nested positions such as `List(Natural)` or `Int -> Natural` need a rule: deep checks, wrappers,
  or a ban.

The call-per-operation cost above, measured on real callers after migration, is the evidence for
revisiting them.

## Delivery

Fold the accepted rows into #280's next plan revision, so that Std changes its signatures once.
Implement in this order:

1. the two modules;
2. the producers;
3. the consumers;
4. the in-repo callers.

Tests:

- every removed error case becomes a type error at compile time: an `Int` where a `Natural` is
  expected;
- `of_int` is tested at `0`, `-1` and the minimum `Int`.

## Open questions

1. **Modules:** `Std.Natural` and `Std.Positive`, like `Std.Option` and `Std.Result`, or one
   module?
2. **Subtraction:** should `Natural.sub` return an `Option`, as proposed, or saturate at zero?
3. **Constants:** is `Natural.of_int 3 : Option(Natural)` acceptable for literals, or should a
   literal syntax be planned?
4. **Operations:** what arithmetic and comparison should the modules offer beyond the list above,
   given that the `Int` operators do not apply?
5. **Scope:** all rows above, or `List` and `Bytes` first?
6. **Index-free APIs:** write their note now, or after this one lands?
