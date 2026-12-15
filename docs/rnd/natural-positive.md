# Natural and Positive

**Earlier proposal, not current behavior.** This design adds two distinct builtin types without
new syntax. Compare the [constrained integer proposal](integer-ranges.md) under review in
[#315 rev 2](https://github.com/vectorian-rs/hiko/issues/315) before using this note for planning.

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
Natural.zero    : Natural
Natural.one     : Natural
Natural.add     : Natural -> Natural -> Natural               (* stops on overflow, like Int + *)
Natural.mul     : Natural -> Natural -> Natural
Natural.sub     : Natural -> Natural -> Option(Natural)       (* None below zero *)
Natural.div     : Natural -> Positive -> Natural
Natural.rem     : Natural -> Positive -> Natural
Natural.eq      : Natural -> Natural -> Bool
Natural.lt      : Natural -> Natural -> Bool
Natural.le      : Natural -> Natural -> Bool
Positive.of_int : Int -> Result(Positive, Positive.Error)
Positive.one    : Positive
Positive.to_natural : Positive -> Natural
```

- **Numeric policy.** This departs from
  [numerics Option A](../language/numerics.md#option-a-width-specific-stdlib-modules), which keeps
  `Int`, `Word` and `Float` as the only numeric primitives and puts other domains in sealed
  modules (`Int32.T`). `Int32` values stay inside scripts. A `Natural`, by contrast, must appear in
  native signatures, which only a builtin type can do. Option A's other rule holds: no operators.
  `+`, `<`, `=` and integer literal patterns do not apply, so arithmetic and comparison go through
  the functions above. If this is accepted, `numerics.md` changes with it.
- **Conventions.**
  - `of_int` follows #272's [`convert`](library-outcomes/rules.md#convert) rule.
  - `sub` takes only the below-zero-is-`None` part of [`time-option`](library-outcomes/rules.md#time-option);
    a difference of two naturals cannot overflow.
  - `add` and `mul` depart from [`checked-number`](library-outcomes/rules.md#checked-number)
    (open question 1).
- **Host boundary.** Host code is outside the type checker. The VM therefore checks every native
  result typed `Natural` or `Positive`, and a violation stops the script as a host bug. This costs
  one comparison per such return (unmeasured). Natives keep a sign assertion on their arguments.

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
| `Format.spaces`, `pad_left`, `pad_right`, `clip`, `column`, `row_with_widths`; `Log.pad_right`; Sre `Report.pad_right`, `Report.repeat` | `Int` widths and counts | `Natural` | negative widths and counts |
| #272 `Json.path_part` | `Index of Int`; `Err` on negative | `Index of Natural` | that `Err` |

The audit leaves out `Format.format_loop`, which #272 makes source-private.

## Why not alternatives

- **A sealed library type** (`type T = Int` with `:>`). Both designs pay for `of_int` at the
  program's edges and for arithmetic through functions. The sealed type differs in two ways:
  - Raw `__Builtin` calls stay typed `Int`, and
    [`package.rs`](../../crates/hiko-compile/src/package.rs) admits `__Builtin` for every
    importer, so any script can still pass a negative to a native.
  - Natives cannot name the type, so each Std producer must wrap its native's `Int` with `of_int`
    and handle an error that cannot happen, and each consumer must call `to_int`.

  The conversion that builtin types avoid at those Std boundaries was measured on the stack VM at
  `5ed96e6`, with a heap-metrics build. Per element:

  | Probe | `Int` | Sealed `Natural` |
  | --- | --- | --- |
  | conversion: `of_int`, match, `to_int` | 10 work, 0 allocs | 29 work, 1 alloc |
  | index loop: `to_int` and a Hiko-level `add` | 11 work, 0 allocs | 18 work, 0 allocs |

  Under `hiko disasm --calls`, the Hiko-level `Natural.add` is `TailCallDirect path=direct-flat
  argc=2` into `GetLocal0 GetLocal1 AddInt Return`, while `Int` `+` is one inline `AddInt`. A
  builtin `Natural.add` would be a native call instead; its cost is unmeasured and may be higher or
  lower.
- **`Word`.** `-` wraps: `SubWord` is `u64::wrapping_sub`
  ([`dispatch.rs`](../../crates/hiko-vm/src/vm/dispatch.rs)), so `0w0 - 0w1` gives a
  valid-looking count. That turns an illegal state into a silently wrong value. `Word` to `Int` is
  also not a widening conversion ([numerics](../language/numerics.md)).
- **Ada-style subtypes.** These would keep `+` and `<` working, but annotations would gain run-time
  meaning, and nested positions (`List(Natural)`, `Int -> Natural`) would need a rule.

<details>
<summary>Probe sources and commands</summary>

The probe files share this header, which uses a local `Maybe` so they need no package imports:

```sml
datatype Maybe(a) = No | Yes of a
signature NATURAL = sig
  type T
  val of_int : Int -> Maybe(T)
  val to_int : T -> Int
  val zero : T
  val one : T
  val add : T -> T -> T
end
structure Natural :> NATURAL = struct
  type T = Int
  fun of_int n = if n >= 0 then Yes n else No
  fun to_int n = n
  val zero = 0
  val one = 1
  fun add a b = a + b
end
fun setup n = n
```

Each probe adds:

```sml
(* conv_bare.hml *)
fun loop i acc = if i = 0 then acc else loop (i - 1) (acc + i)
fun probe n = loop n 0
(* conv_opt.hml *)
fun conv k = case Natural.of_int k of Yes v => Natural.to_int v | No => 0
fun loop i acc = if i = 0 then acc else loop (i - 1) (acc + conv i)
fun probe n = loop n 0
(* int_loop.hml *)
fun loop i n acc = if i >= n then acc else loop (i + 1) n (acc + 1)
fun probe n = loop 0 n 0
(* nat_loop.hml *)
fun loop i n acc = if Natural.to_int i >= n then acc else loop (Natural.add i Natural.one) n (acc + 1)
fun probe n = loop Natural.zero n 0
```

The command and its per-element output:

```text
$ cargo build -p hiko-cli --features heap-metrics
$ hiko probe --config hiko.toml --policy benchmark --sizes 0,1000 <probe>.hml
conv_bare  growth 0..1000 work/elem=10.00 allocs/elem=0.00
conv_opt   growth 0..1000 work/elem=29.00 allocs/elem=1.00
int_loop   growth 0..1000 work/elem=11.00 allocs/elem=0.00
nat_loop   growth 0..1000 work/elem=18.00 allocs/elem=0.00
```

</details>

## Not covered

- **Out-of-bounds indices.** An index below a length is a relation between two values, not a
  sign. Making it unrepresentable needs APIs without indices, such as folds, iteration and slices
  that carry their own bounds. That needs a note of its own.
- **`Int` division.** Division by zero on `Int` still stops the script.

## Delivery

Order of work:

1. builtin types, host signatures and the check on native results;
2. `Std.Natural` and `Std.Positive`;
3. producers, then consumers;
4. in-repo callers.

Tests:

- every removed error case, including in raw `__Builtin` calls, is a type error;
- `of_int` at `0`, `-1` and the minimum `Int`;
- a native that returns a negative `Natural` stops the script.

## Open questions

1. Should `Natural.add` and `mul` stop on overflow like `Int` `+` (proposed), or return
   `Overflow` like #272's `checked-number`?
2. Should `Natural.sub` return an `Option` (proposed) or saturate at zero?
3. `Natural.of_int 3` returns a `Result`. Is that acceptable for literals, or should a literal
   syntax be planned?
4. Should indices change now (proposed), or together with APIs without indices?
