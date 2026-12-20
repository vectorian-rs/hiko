# Numeric Policy

This document is the source of truth for Hiko's numeric representation and
width-specific numeric module policy.

## Integer subranges

The [phase 1 design](definition.md#integer-subranges-315-phase-1) uses inclusive
intervals of signed Int, not distinct storage widths. Natural starts at 0 and
Positive at 1; both end at Int.max. Equal bounds denote equal ranges. At a known
scalar target a literal must fit, and a range can widen only if the target
contains its entire interval. A bound Int requires an explicit case to narrow.
Arithmetic returns Int, not the operand range. These rules do not introduce
variance for lists or functions. The full interval is Int, not a narrowing
target. A computed constant such as `2 + 1` is not a literal. Ranges use the
signed Int representation, including in messages. The names Natural and
Positive need no import.

A checked case evaluates its input once. Only the success binder receives the
proper subrange type; the fallback sees the original input. See the
[integer range evidence](../verification/verification.md#integer-ranges)
for the distinction between model laws and implementation tests.

Import `Std.Natural` or `Std.Positive` for checked operations:

- Each module defines `one`, its own `datatype Error = OutOfRange of Int` and
  `of_int`, returning `Result.Ok` or `Result.Err (OutOfRange n)` with the original input.
- `Positive.to_natural` widens explicitly. `Natural` also provides `zero` and `to_int`.
- `Natural.add` and `mul` stop on Int overflow. `Natural.sub a b` returns
  `Option.None` if `a < b`, otherwise `Option.Some` of `a - b`.
- `Natural.div n p` and `rem n p` use a Positive divisor and return a Natural.
  `Natural.eq`, `lt` and `le` compare two Naturals in argument order.

## Standard library domain policy

Choose a domain by meaning, not by whether a sample happens to be positive.

| Meaning | Public contract |
| --- | --- |
| Length, count, zero-based index, physical byte offset, width, duration magnitude | `Natural` |
| Nonzero divisor of a Natural, exclusive upper bound of a random draw | `Positive` |
| Epoch reading, signed zone offset, general numeric payload | `Int` |
| Calendar date or duration with units | Keep the abstract type; constrain its components separately. |

A status, ID or calendar field is not a count. Keep its existing representation
unless the API defines a more specific domain. Document the unit: the length of
`"é"` is one Unicode scalar but two UTF-8 bytes. A Natural index can still be
past the end. Use Option for a missing element and Result for a required slice
that does not fit, including when both arguments are individually valid.

Accept Int at validation boundaries. Narrow once with a range case or
`Natural.of_int` and propagate the failure; never clamp or reinterpret the sign.
A fitting literal at a known scalar target needs no conversion. A bound Int
or the result of ordinary arithmetic does. Test function signatures as well as
calls: scalar widening can hide an overly broad parameter in a call test.

## Core Numeric Representations

Hiko has three core numeric primitives:

```text
Int   = i64
Word  = u64
Float = f64
```

| Hiko type | VM/Rust representation | Notes                    |
| --------- | ---------------------- | ------------------------ |
| `Int`     | `i64`                  | Signed 64-bit integer    |
| `Word`    | `u64`                  | Unsigned 64-bit integer  |
| `Float`   | `f64`                  | IEEE-754 binary64 double |

`Std.Int` provides `Int.compare : Int * Int -> Ordering.Ordering`. The
constructors in `Std.Ordering` describe the first operand relative to the
second: `Smaller`, `Bigger` or `Equal`. Comparison works across the full
signed range without subtracting the operands.

These representations are part of the language/runtime contract. Conversion
rules and future width-specific modules may rely on them.

## Core Operators

Core numeric operators are a closed compiler-resolved surface over the core
numeric primitives. They are not an extensible typeclass, trait, or implicit
conversion mechanism.

| Operators | Operand types | Result |
| --- | --- | --- |
| `+ - * / mod` | `Int`, `Float` or `Word` (both operands the same) | the operand type |
| `< > <= >=` | `Int`, `Float` or `Word` (both operands the same) | `Bool` |
| `~` | `Int` or `Float` | the operand type |
| `= <>` | an equality type: `Int`, `Float`, `Word`, `Bool`, `Char`, `String`, `Unit`, `Bytes`, `Pid(a)`, or tuples of these | `Bool` |

The compiler decides each operator's operand type from the program and emits
the typed instruction (`AddInt`, `AddFloat`, `AddWord`, ...). There is no
dispatch at run time.

**Resolution rule.** An operator whose operand type is still unknown where it
appears waits: code later in the same top-level declaration may decide the
type, and until then the operand type is not generalized. If the type is still
unknown at the end of the top-level declaration, that is an error asking for
an annotation. A `local ... in ... end` block is one declaration, and so is a
`structure` together with its signature, so a later member or the signature
can decide an earlier member's operator. A module brought in by `import` is checked on its own, even inside `local`: the importer's code never
decides the module's operators. Hiko never picks a default type, unlike Standard ML, which
defaults to `int`. Literals are not overloaded: `1` is always `Int`, `1.0`
always `Float`, `0w1` always `Word`.

```sml
fun f (a, b) = let val d = a - b in d * sqrt d end  (* float: sqrt decides *)
fun square x = x * x                                (* error: nothing decides *)
fun square (x : Int) = x * x                        (* int *)
```

Width-specific numeric types must not add new meanings to core operators. For
example, `Int32.Int32` values must use `Int32.add`, not `+`.

## Option A: Width-Specific Stdlib Modules

This policy is named **Option A**. Older planning text referred to the same
direction as "Option B"; that name is superseded and should not be used in new
docs, issues, or reviews.

Hiko's width-specific numeric design is OCaml-style module APIs:

- keep `Int`, `Word`, and `Float` as the only core numeric primitives
- expose fixed-width domains through stdlib modules such as `Int32`, `Word32`,
  and `Float32`
- expose opaque `type T` values from those modules
- use concrete functions such as `Int32.add`, `Word32.wrapping_add`, and
  `Float32.mul`
- do not add new operators or numeric inference rules for these module types

The initial stdlib module set is:

- `Int32`
- `Word32`
- `Float32`

These modules reuse existing immediate VM values:

| Module type       | Runtime representation | Required invariant                     |
| ----------------- | ---------------------- | -------------------------------------- |
| `Int32.Int32`     | `Value::Int(i64)`      | Stored value fits `i32`                |
| `Word32.Word32`   | `Value::Word(u64)`     | Stored value fits `u32`                |
| `Float32.Float32` | `Value::Float(f64)`    | Stored value was rounded through `f32` |

Rust builtins validate inputs and canonicalize outputs at every boundary. The
payload uses the existing value representation, including inside a Result.

## Conversion Rules

Widening conversions from width-specific module types to wider core types are
infallible:

| Conversion         | Reason                                                        |
| ------------------ | ------------------------------------------------------------- |
| `Int32.to_int`     | `i32 -> i64` always fits                                      |
| `Word32.to_word`   | `u32 -> u64` always fits                                      |
| `Word32.to_int`    | `u32 -> i64` always fits because `u32::MAX < i64::MAX`        |
| `Float32.to_float` | `f32 -> f64` is exact; the stored `f64` is returned unchanged |

Narrowing integer conversions from core types are checked by default:

- `Int32.of_int` checks `i32::MIN..=i32::MAX`
- `Word32.of_word` checks `0..=u32::MAX`
- `Word32.of_int` rejects negative values and values above `u32::MAX`

These return `Result.Result`, with `Int32Error.OutOfRange` or
`Word32Error.OutOfRange` for invalid inputs. Use the ordinary conversion
names, not a second `checked_` API. The opaque width types are unchanged.
`Word.to_int` also checks that the unsigned value fits the signed range;
`Word.of_int` rejects negative values. Both report `Word.OutOfRange`.

`Int.of_string` and `Word.of_string` trim whitespace and distinguish
`InvalidSyntax` from `OutOfRange`. A minus sign is invalid unsigned syntax.
`Char.of_int` returns `Err (Char.InvalidScalar n)` outside the Unicode scalar
range, including surrogates. `Float.ceil` and `Float.floor` report `NonFinite`
or `OutOfRange` instead of converting to zero or clamping.

## Arithmetic Semantics

Both integer width modules return Results from `add`, `sub`, `mul`, `div` and
`rem`. The companion error module distinguishes `Overflow` from
`DivisionByZero`. Signed minimum divided by −1 overflows for both quotient
and remainder. `Int32.neg` and `Int.abs` report overflow on their respective
minima. `Int32.wrapping_add` and both modules' `saturating_add` still return
bare values. These rules do not change the core operators.

Float width modules follow IEEE-754 behavior for their width:

- `Float32.of_float` rounds through `f32`
- overflow, underflow, subnormals, infinity, NaN, and signed zero are valid
  `Float32.Float32` values
- arithmetic must operate in `f32` precision and then store the canonical widened
  `f64` value

The correct implementation shape is:

```rust
let a: f32 = unpack_f32(lhs)?;
let b: f32 = unpack_f32(rhs)?;
pack_f32(a + b)
```

The incorrect implementation shape is:

```rust
Value::Float(lhs_f64 + rhs_f64)
```

The latter silently accumulates `f64` precision and violates `Float32.Float32`
semantics.

## Verification Expectations

Width-specific modules need boundary tests for:

- signed min/max values
- signed overflow and underflow
- `MIN / -1`
- divide-by-zero and remainder-by-zero
- negative and too-large conversions into unsigned widths
- wrapping and saturating variants
- shift amounts at `width - 1`, `width`, and `width + 1`
- `Float32` rounding, overflow to infinity, underflow/subnormals, NaN, signed
  zero, and no accidental `f64` precision accumulation

The bounded TLA+ model in
[`specs/tla/NumericWidthSemantics.tla`](../../specs/tla/NumericWidthSemantics.tla)
captures the semantic invariant checks for Int32/Word32 conversion and add
variants, plus a symbolic Float32 rounding invariant. Rust unit tests remain the
source of truth for actual `TryFrom`, `checked_*`, `wrapping_*`, `saturating_*`,
and IEEE-754 behavior.
