# Which guarantees should a Hiko API communicate?

**Design direction, not a language specification or release commitment.** Start
with three questions: what does a value mean, when does the operation run, and
who permits it? A checked port is not a socket. A function that builds a request
is not necessarily the function that sends it.

## Choose the guarantee before choosing syntax

| Need | Mechanism today | What callers know |
| --- | --- | --- |
| Give a familiar shape a name | `type Username = String` | A `String` still fits. The name documents intent. |
| Prevent mixing domains | `datatype UserId = UserId of Int` | A `ProductId` does not fit. An exported constructor still accepts any `Int`. |
| Restrict construction | Abstract type in a signature, sealed with `:>` | Clients use the exposed operations. Private representation and constructors stay hidden. |
| Restrict numeric values | [Integer subranges](../language/numerics.md#integer-subranges) | Equal bounds denote equal ranges. Bounds alone do not distinguish domains. |
| Identify a resource | [Host-issued handles](../architecture/extensions.md) | The host owns issuance and checks resource use. A well-typed value alone is not permission. |

These are not successive levels of safety. Identity prevents substitution;
opacity restricts access; validation establishes a particular fact. An opaque
module can still export an unchecked constructor. A transparent record can
contain validated fields without enforcing relationships between them.

For example, the [existing `UserId` implementation](../../src/Domain/UserId.hml) hides
`CheckedUserId`, checks positivity in `create` and exposes `value`. The
[order example](../../examples/language-design/domain/validated_identifiers.hml)
combines two distinct IDs in a record. Use that approach first in the
[proposed S3 pilot](https://github.com/vectorian-rs/hiko/issues/273), without
waiting for syntax changes. Decoding can check that an ARN matches a name;
a caller assembling a new public record from two valid fields can break that
relationship. If every value must preserve it, hide record construction too.

## Two shorthand experiments

**Proposed syntax only.** Compare these declarations with today's single-case
`datatype` and [opaque module](../language/modules.md#ascription-semantics).
Keep the existing forms available. The [Roc study](https://github.com/vectorian-rs/hiko/pull/438)
considers `datatype UserId of Int` instead of a new `nominal` keyword. Compare
both spellings against the same tests. Neither is selected here.

```sml
nominal UserId = Int
nominal ProductId = Int

fun find_user (id : UserId) = id
val wrong = find_user (ProductId 42)
```

The first declaration would mean `datatype UserId = UserId of Int`, including
public construction and pattern matching. Reject the last argument at its use:
expected `UserId`, received `ProductId`. Preserve qualified names if two modules
export the same spelling. No implicit unwrapping, coercion or representation
optimization follows from shorthand.

```sml
opaque Port = Int struct
  fun make n =
    if n >= 0 andalso n <= 65535 then Option.Some (Port n)
    else Option.None

  fun to_int (Port n) = n
  fun to_string (Port n) = Int.to_string n
end
```

The sketch assumes `Std.Option` and `Std.Int` in scope. `Port.make 443` succeeds;
`Port.make 99999` returns `None`. Accept 0 and 65535; reject negative values and
65536. This is a numeric port, not a guarantee of a connectable endpoint.
Outside the body, reject `Port 99999` and attempts to match the private constructor.

**Open question: what gets exported?** Prefer a named module with an abstract
`Port.Port` and explicit public operations. Compare an explicit export list
against today's signature. Never expose a private helper simply because its type
can be inferred. Test constructor aliases, destructuring, re-exports, separate
imports and signature matching. Repeated imports of the same owner must agree;
unrelated definitions must not. Check old identifiers named `nominal` or `opaque`
before reserving words. Drop the shorthand if it adds a second module system or
saves little after the public interface is specified.

## Keep operations with their types

Use ordinary module-qualified calls, not method lookup. Illustrative APIs:
`UserId.make`, `UserId.to_int`, `Port.to_string`, `Url.parse`, `Url.hostname`,
`Duration.from_seconds`, `Duration.to_milliseconds`, `NonEmptyList.make`,
`NonEmptyList.head` and `NonEmptyList.tail`. These are not installed APIs or a
request to rename `UserId.create`. Prefer `Option` for an unambiguous absence
and `Result` when the caller can act on the reason. Document units, conversion
overflow and exactly what a parser checks.

For instance, a successful `Url.parse` could establish syntax. A proposed
`Client.get!` would still require host authorization at execution. Test a valid
URL under a denying policy with zero dispatches. Test invalid input separately.
Neither validation, importing the module nor the `!` marker creates a grant.

## Separate evaluation, effects and cost

Today [List.map](../../libraries/Std-v0.1.0/modules/List.hml) can invoke an
effectful callback. The [file example](../../examples/filesystem/glob_walk.hml)
uses that behavior. The [purity study](https://github.com/vectorian-rs/hiko/pull/437)
proposes a different rule. Do not label today's `map` unconditionally pure.

| Proposed interface | When does work happen? | What should distinguish it? |
| --- | --- | --- |
| `Std.List` | Eager, finite collections | Pure transformations under the proposed checker. `find` may stop invoking its predicate early. |
| `Std.Seq` | Explicit demand | Pure, replayable, non-memoized. A second traversal repeats work. No implicit conversion from a live resource. |
| `Std.Eff` | Explicit sequential execution | State order, whether failure stops later actions, and what results survive. Authority and quotas remain runtime decisions. |

For a sequence experiment, request zero, one and three elements from a producer
with a failing fourth step. Never force step four for those requests. Traverse
twice and use a test observer outside the pure program to check recomputation.
A filter with no matching element may search forever even for one output.
A full fold may not finish on infinite input. Verify terminal budget refusal,
not a fabricated `None`. Test stack depth and retained data independently.

For effect migration, compare a callback returning `Err` at element two in a
three-element input. Attempting all three and stopping at two are different
contracts. Preserve the intended trace explicitly. A terminal refusal is not a
recoverable `Err`. For purity, distinguish returning a closure from invoking it;
a single flag on a function name cannot describe both applications.

## Decision register

Preferences guide examples; proposals require review. The rows below do not
approve implementation. Current rules remain in the [language reference](../language/index.md).

| # | Direction | Status and next check |
| --- | --- | --- |
| 1 | `snake_case` for functions | Style preference, not a parser restriction. |
| 2 | Prefer `$"Hello, {name}!"` for display | Existing [templates](../language/definition.md#string-templates); keep tool arguments structured. |
| 3 | Transparent type aliases | Preserve interchangeability. |
| 4 | Concise nominal declarations | Compare with one-constructor datatypes and reject cross-domain substitution. |
| 5 | Concise opaque declarations | Resolve export visibility before choosing syntax. |
| 6 | Module-qualified operations | Use existing modules; no dispatch mechanism. |
| 7 | Validated domain values at boundaries | Check every construction path; use primitives where no distinction matters. |
| 8 | Host-issued handles | Preserve issuance, lifetime, ownership and permission checks separately. |
| 9 | Infer and enforce purity | Research in #437; include denied attempts and trusted native classifications. |
| 10 | Mandatory `!` for named effectful operations | Proposed in #437, not current syntax. Test aliases and partial applications. |
| 11 | Keep `->` with latent effects per application | Resolve separately written nested signatures first. |
| 12 | Purity soundness | Propose a finite-prefix proof for a named core, not the entire VM. |
| 13 | Eager by default, explicit delay | Distinguish eager arguments from conditional callback invocation. |
| 14 | Eager finite `List`, pure transformations | Purity restriction requires a migration, not a documentation edit. |
| 15 | `Std.Seq` | Test demand, replay, nontermination and memory retention. |
| 16 | `Std.Eff` | Test order, partial failure and terminal refusal. |
| 17 | Avoid accidental quadratic traversal | Prefer one pass; do not imply constant-time indexing for sequential data. |
| 18 | Stack-safe consumption | Verify tail-recursive consumers on both VM configurations with long inputs. |
| 19 | Complexity diagnostics | Compare repeated prefix scans against a single pass and a bounded-index negative control. |
| 20 | Growth testing | Extend [existing checks](../measurements/growth-audit.md); separate VM work, host work, heap and time. |
| 21 | Accessible API classifications | Require text with color, effects, evaluation, failure, authority and runtime/space complexity. |
| 22 | Arbitrary-precision integers | Research only; bound parsing, arithmetic, allocation and formatting by operand and result size. |

## Research boundaries

- **R1 — [Purity](https://github.com/vectorian-rs/hiko/pull/437):** keep the proof target, counterexamples and migration sequence in that study.
- **R2 — Domain APIs:** compare the two sketches against existing code. Count boilerplate, but decide on clarity, diagnostics and leakage tests.
- **R3 — Sequences:** test the demand and failure traces above. Do not depend on a pure callback guarantee before R1 establishes it.
- **R4 — Documentation:** generate accessible HTML in Hiko. Distinguish `ALIAS`, `NOMINAL`, `OPAQUE`, `HOST HANDLE` and `VALIDATED`; link the invariant and its evidence. Never infer validation from opacity.
- **R5 — Growth:** compare repeated `List.nth` over increasing indices with a fold at n, 2n and 4n. The quadratic risk is an **unmeasured hypothesis** here. Require a reproducible counterexample and false-positive controls before adding warnings.
- **R6 — BigInt:** test budget boundaries, cancellation and oversized intermediates before proposing a public API. Do not change fixed-width arithmetic implicitly.

[Research tracker #439](https://github.com/vectorian-rs/hiko/issues/439) lists
the dedicated studies. These are not six scheduled deliveries. Keep import
provenance in [#382](https://github.com/vectorian-rs/hiko/issues/382) and
release decisions in [#213](https://github.com/vectorian-rs/hiko/issues/213).
