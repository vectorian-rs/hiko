# Natural and Positive

**Proposal only; no code change.** It adds two builtin types but no syntax. Scope and timing are
settled in the next plan revision of [#280](https://github.com/vectorian-rs/hiko/issues/280), and
implementation needs Gate 1.

## Rule

Every count, size, length, index, width, duration and bound in a Std or bundled-library signature
has type `Natural`. A bound or divisor that must be non-zero has type `Positive`. A negative count
or a zero bound then becomes a type error instead of a run-time outcome.

The check moves to the edge; it does not disappear. An `Int` from outside the program is checked
once, when it becomes a `Natural`.

## Design

`Natural` and `Positive` are builtin types, as `Int` and `Rng` are. At run time each is a
`Value::Int`. Host signatures name them, so natives return them directly and the type checker
rejects a negative even in raw `__Builtin` calls. Their functions live in `Std.Natural` and
`Std.Positive`, the way `Int`'s live in `Std.Int`:

```sml
Natural.of_int  : Int -> Result(Natural, Natural.Error)       (* Err (OutOfRange n) *)
Natural.to_int  : Natural -> Int
Natural.add     : Natural -> Natural -> Natural               (* stops on overflow, like Int + *)
Natural.mul     : Natural -> Natural -> Natural
Natural.sub     : Natural -> Natural -> Option(Natural)       (* None below zero *)
Natural.div     : Natural -> Positive -> Natural
Natural.rem     : Natural -> Positive -> Natural
Positive.of_int : Int -> Result(Positive, Positive.Error)
Positive.to_natural : Positive -> Natural
```

- **Conventions:** `of_int` follows #272's [`convert`](library-outcomes/rules.md#convert) rule
  and `sub` follows [`time-option`](library-outcomes/rules.md#time-option). `add` and `mul` depart
  from [`checked-number`](library-outcomes/rules.md#checked-number) (open question 1).
- **Arithmetic:** the core operators do not apply to `Natural`
  ([numerics, Option A](../language/numerics.md#option-a-width-specific-stdlib-modules)), so
  arithmetic goes through these functions.
- **Natives:** they keep a sign assertion. A negative value at a native is a type-checker or VM
  bug, never a script error.

## Audit at `5ed96e6`

| Function | Today, bad sign | Proposed | Removed |
| --- | --- | --- | --- |
| `List.length`, `String.length`, `String.byte_length`, `Bytes.length`, `Json.length`, `Time.to_ms`, `Time.to_s` | return `Int` | return `Natural` | — |
| `List.nth` | `Int` index; `None` | `Natural` | `None` now only means past the end |
| `List.take`, `List.drop` | `Err (InvalidCount n)` | `Natural -> List(a) -> List(a)` | `Result`, `List.Error` |
| `String.substring`, `Bytes.slice` | stops | `Natural` start and length | sign stop; past the end follows [`range`](library-outcomes/rules.md#range) |
| `Bytes.get` | stops | `Natural` index | sign stop; past the end follows [`byte-lookup`](library-outcomes/rules.md#byte-lookup) |
| `Random.entropy`, `Random.bytes` | stops | `Natural` count | #272 `InvalidCount` |
| `Random.int_between` | stops on a bound ≤ 0 | `Positive -> Random.T -> Natural * Random.T` | #272 `InvalidBound` |
| `Time.from_ms`, `Time.from_s`, `Dur of Int` | stops; `Dur` builds negatives | `Natural`; `Dur of Natural` | #272 `NegativeDuration` |
| `Format.spaces`, `pad_left`, `pad_right`, `clip`, `column`, `row_with_widths`; `Log.pad_right`; Sre `Report.pad_right` | `Int` widths | `Natural` widths | negative widths |
| #272 `Json.path_part` | `Index of Int`; `Err` on negative | `Index of Natural` | that `Err` |

## Why not alternatives

- **A sealed library type** (`type T = Int` with `:>`). It costs extra work in loops and allocates
  on every conversion, and it leaves raw `__Builtin` calls typed `Int`
  ([`package.rs`](../../crates/hiko-compile/src/package.rs) admits `__Builtin` for every importer).
  `:>` also hides the representation from natives and other Std modules. Producers would have to
  call `of_int` and handle an error that cannot happen, and consumers would call `to_int` before
  every native. Measured at `5ed96e6` (heap-metrics build), with
  `hiko probe --config hiko.toml --policy benchmark --sizes 0,1000`, per element:

  | Probe | `Int` | Sealed `Natural` |
  | --- | --- | --- |
  | index loop with `to_int` and `add` | 11 work, 0 allocs | 18 work, 0 allocs |
  | `of_int`, match, `to_int` | 10 work, 0 allocs | 29 work, 1 alloc |

  `hiko disasm --calls` explains the gap: `Natural.add` is
  `TailCallDirect path=direct-flat argc=2` into `GetLocal0 GetLocal1 AddInt Return`, while `Int`
  `+` is one inline `AddInt`. The cost of builtin arithmetic calls is unmeasured.
- **`Word`.** `-` wraps: `SubWord` is `u64::wrapping_sub`
  ([`dispatch.rs`](../../crates/hiko-vm/src/vm/dispatch.rs)), so `0w0 - 0w1` gives a valid-looking
  count. That turns an illegal state into a silently wrong value. `Word` to `Int` is also not a
  widening conversion ([numerics](../language/numerics.md)).
- **Ada-style subtypes.** These would keep `+` working, but annotations would gain run-time
  meaning, and nested positions (`List(Natural)`, `Int -> Natural`) would need a rule.

## Not covered

- **Out-of-bounds indices.** An index below a length is a relation between two values, not a
  sign. Making it unrepresentable needs APIs without indices, such as folds, iteration and slices
  that carry their own bounds. That needs a note of its own.
- **`Int` division.** Division by zero on `Int` still stops the script.

## Delivery

Order of work:

1. builtin types and host signatures;
2. `Std.Natural` and `Std.Positive`;
3. producers, then consumers;
4. in-repo callers.

Tests:

- every removed error case, including in raw `__Builtin` calls, is a type error;
- `of_int` at `0`, `-1` and the minimum `Int`.

## Open questions

1. Should `Natural.add` and `mul` stop on overflow like `Int` `+` (proposed), or return
   `Overflow` like #272's `checked-number`?
2. Should `Natural.sub` return an `Option` (proposed) or saturate at zero?
3. `Natural.of_int 3` returns a `Result`. Is that acceptable for literals, or should a literal
   syntax be planned?
4. Should indices change now (proposed), or together with APIs without indices?
