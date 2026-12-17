# Constrained integers: design and implications

**Approved phase 1 design, not yet shipped.** [#315 rev 2](https://github.com/vectorian-rs/hiko/issues/315)
defines phase 1. Phases 2 and 3 are research questions, not commitments. The
[earlier design](natural-positive.md) and [draft #319](https://github.com/vectorian-rs/hiko/pull/319)
use two distinct primitives instead. See [numeric policy](../language/numerics.md) for what ships.

Check an integer where it enters a domain, then let callers use that guarantee. An octet fits
in a nonnegative count. A count does not necessarily fit in an octet. Neither fact says that four
octets are an IP address rather than a color, or how they should be stored. See the
[IPv4 comparison and measurements](ipv4-representations.md) for that separate decision.

## Language influences

These are design comparisons, not claims about which language invented a feature.

| Reference | What to borrow | Limit in Hiko |
|---|---|---|
| Standard ML | Algebraic datatypes, pattern matching and Hindley–Milner inference | Keep type equality separate from checking against a known target. |
| OCaml and Standard ML | [Modules, signatures and opaque types](../language/modules.md) | Hide representations without adding a numeric primitive per domain. |
| [Ada](https://www.adaic.org/resources/add_content/standards/12rm/html/RM-A-1.html) | Inclusive integer subtypes, including Natural and Positive | Do not copy [assignment checks that can raise](https://www.adaic.org/resources/add_content/standards/12rm/html/RM-5-2.html). |
| [Typed Racket](https://docs.racket-lang.org/ts-reference/type-ref.html) | Numeric hierarchy; later, refinement from tests | No general subtyping or implicit promotion to floating point. |
| [Rust](https://doc.rust-lang.org/book/ch09-02-recoverable-errors-with-result.html) | Explicit recoverable errors | Keep [Hiko's Result policy](../language/error-handling.md). The caller decides how to handle bad input. |
| [SPARK](https://docs.adacore.com/spark2014-docs/html/ug/en/source/proof_checks_table.html) | Prove range and overflow obligations when possible | No external prover required for ordinary scripts. |

## Core semantics proposed for phase 1

| Feature | Rule |
|---|---|
| Integer representation | Keep signed 64-bit `Int`. A range does not specify storage width, alignment or byte order. |
| Constrained integers | Nonempty, inclusive, constant integer bounds. Reject reversed or out-of-Int bounds. |
| Type hierarchy | Mathematical range containment. Equal bounds mean equal scalar types. |
| Natural and Positive | Predefined ranges starting at 0 and 1 respectively, both ending at Int.max. |
| Safe widening | Implicit only when the source fits a known scalar target. No implicit conversion between Int, Word and Float. |
| Narrowing | Explicit checked match on dynamic input. An annotation is not a request for a runtime check. |
| Integer literals | Check signed literals against the expected range. Without one, integer literals remain Int. |
| Arithmetic | Int-family arithmetic returns Int. Preserve overflow and zero-divisor stops, never wrap. Comparisons return Bool. Word rules are unchanged. |
| Semantic identity | Use a datatype or opaque type when two domains with the same bounds must not mix. |
| Type inference | Retain exact unification. Check scalar compatibility directionally at known annotations and concrete arguments. |
| General subtyping | None. No implicit lifting through containers, callbacks, polymorphic schemes or module signatures. |
| Narrowing failures | Out-of-range literals are static errors. Dynamic narrowing has a fallback, not an implicit exception. |

This would qualify the [whitepaper's non-goal of implicit conversions](../project/whitepaper.md#non-goals):
only the guarantee changes, not the underlying Int value. Do not guess between representations.

## A fixed hierarchy we can verify

Keep the predefined chain closed: `Positive ⊆ Natural ⊆ Int`. Users cannot register a widening,
override an operator or assert a subtype edge. The proposed extension allows new *bounds*, not
new rules. For source S and target T the scalar containment test is:

```text
T.low <= S.low andalso S.high <= T.high
```

This matrix gives expected results for every pair of built-ins and one user range. Rows are
sources. A “no” means the source type alone is insufficient, not that every value is invalid.

| Source → target | Positive | Natural | Int | Octet (0..255) |
|---|---|---|---|---|
| Positive | yes | yes | yes | no |
| Natural | no | yes | yes | no |
| Int | no | no | yes | no |
| Octet | no | yes | yes | yes |

Positive and Octet overlap. Zero rules out one direction; 256 rules out the other. The relation
is a partial order on normalized intervals, not a tree. Reflexivity follows from equal endpoints,
transitivity from chaining the two inequalities, and mutual containment implies equal endpoints.

**Stricter alternative:** freeze the entire automatic hierarchy to the three predefined types.
Then an Octet passed to a Natural parameter would need an explicit conversion even though it fits.
This gives a finite table to audit but makes user ranges less useful. It is not the rule in rev 2.

**Model check, not a compiler test.** Using exact integers and the signed 64-bit endpoints,
the containment rule matched all 16 cells above and satisfied transitivity on all 64 triples.
As a separate check, generate all 153 nonempty intervals with endpoints from −8 through 8.
For each ordered pair S, T compare the endpoint test with “every integer in S is in T” by
enumerating the values. All 23,409 pairs agreed, including overlapping and singleton ranges.

A compiler implementation should repeat these checks and test signed extremes, values just
outside each bound where representable, and invalid native results. The model alone does not
establish that annotations, generated code or host values respect the rule.

## Three phases and their consequences

### Phase 1 — Constrained integers

Proposed syntax, **not executable today**. The first two lines describe predefined types; users
would not redeclare them. `Int.min` and `Int.max` here are bound syntax, not new Std.Int values.

```sml
type Natural = Int range 0 .. Int.max
type Positive = Int range 1 .. Int.max
type Octet = Int range 0 .. 255
type Prefix4 = Int range 0 .. 32
type OffsetMinutes = Int range ~840 .. 840
```

```sml
import Std.Result (Ok, Err)

val p : Positive = 3
val n : Natural = p
val i : Int = n
val b : Octet = 255
val sum = b + 1                    (* Int 256, not Octet *)
fun octet raw =
  case raw of
      x in Octet => Ok x
    | bad => Err bad
```

- **Callers:** `val b : Octet = 256` fails at the literal. A bound Int, even one initialized
  with 3, needs checking. Evaluate the scrutinee once. Only `x` gains the guarantee; `bad`
  retains the input type. Both arms are required and their result types must agree.
- **Inference:** an expected type can guide fields of a fresh tuple or record, including a
  constructor payload. Do not silently convert a previously bound product or a `List(Int)`.
  Mixed branch results do not infer a wider common type. Ambiguous operators remain errors.
- **Compiler and runtime:** keep parser, formatter and editor grammar in sync. Report the
  intended alias, bounds and failing expression. Preserve type-work limits and checked arithmetic
  on both VMs. Validate host results for predefined ranges. Do not accept arbitrary range names
  in native signatures or grant new capabilities.
- **Libraries:** keep a checked subtraction returning an Option when the result must stay
  nonnegative. Ordinary subtraction returns Int. Audit producers, consumers and callers separately
  before [#316](https://github.com/vectorian-rs/hiko/issues/316). Reserving predefined names can
  break existing declarations. Do not silently change APIs.

### Phase 2 — More precise inference

Investigate operator-specific results, interval arithmetic, range-aware exhaustiveness and
branch-local facts about immutable bindings. Compare with phase 1 on the same inputs:

| Expression | Phase 1 | Candidate guarantee on successful evaluation |
|---|---|---|
| Positive + Natural | Int | Positive |
| Natural - Natural | Int | Int; the difference may be negative |
| Positive / Positive | Int | Natural; integer division can give zero |
| Octet + Octet | Int | 0..510, not Octet |
| Octet * Octet | Int | 0..65025 |

A result guarantee is not proof that the operation succeeds. Adding one to the maximum Int must
still stop. Use wider intermediates for bound calculations; never wrap a bound. Define what happens
when precision is lost, branches join or a name is shadowed. Check that facts do not escape their
branch, inference stays predictable and work remains bounded. Do not enumerate a 64-bit range
for pattern coverage. Any change to inferred public types needs a compatibility review.

### Phase 3 — Relationships and stronger domain models

Explore fixed-size collections, units and optional proof of relationships between values.
An index being Natural does not prove `index < length`. A day in 1..31 can still be February 30.
A positive page size does not prove that multiplying it by an index fits in Int. Keep validation
for these relationships. If proofs are considered, specify resource limits, reproducibility and
what users see when a proof fails or times out. Unknown must never count as proved.

## How to evaluate changes

Use the [language-design examples](../../examples/README.md#language-design-examples) to compare
accepted inputs, rejected inputs, diagnostics and measured behavior. In particular, keep the
CIDR distinction between malformed input and a valid nonmember: a validated membership test
could return Bool, but its decoder must still report malformed addresses and prefixes.
