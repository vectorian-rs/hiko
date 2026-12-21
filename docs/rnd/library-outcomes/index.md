# Library outcome contracts — proposal for #272

**Historical baseline, not the current export list.** [List, Option and Result](https://github.com/vectorian-rs/hiko/pull/282),
[Std and HTTP](https://github.com/vectorian-rs/hiko/pull/304) and [provider and Sre changes](https://github.com/vectorian-rs/hiko/pull/375)
merged. [#272](https://github.com/vectorian-rs/hiko/issues/272) tracks aggregate verification.
Use [error handling](../../language/error-handling.md) for current behavior. The matrices,
notation and open decisions below describe the original proposal, including its pre-removal
[effects](../../language/effects.md). The original scope excluded records, sorting,
Secrets Manager, live service calls and timing.

## Scope

Baseline: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`, 415 source-owned exports in 39 Std, Http,
Hash, Sre, Aws and Github source modules, including aliases, exported helpers, constructors, effects
and `FiberInternal`. The matrices list only the exports that change; the PR records the inventory
method. Raw builtin coverage stays in the [builtin audit](../../builtins/builtin-audit.md).

Export links in the matrices and cost catalogs point to that baseline, not today's files.
Four additions absent there use the later [source snapshot](https://github.com/vectorian-rs/hiko/tree/e9ce9de4190f70c9b9a17791f7d024f3d2abfb20):
`List.InvalidCount`, `Option.or_else`, `Option.unwrap_or_else` and `String.byte_length`.
Do not use the historical counts as a current inventory.

The baseline compiler still leaks ambient names (#258). This proposal specifies the intended
source-owned API. Before Gate 1, compare it with #258's resolved source interfaces.

| Page | Contents |
|---|---|
| [Std matrix](std.md) | Changed Std exports |
| [Extension matrix](extensions.md) | Changed Hash, Http, Aws, Github and Sre exports |
| [Baseline behavior](baseline-behavior.md) | Baseline failure/absence behavior versus the proposal |
| [Rules](rules.md) | Per-row behavior rules |
| [Boundaries](boundaries.md) | Error declarations, native adaptation, extension ABI map |
| [Checks](checks.md) | Proposed test case families |
| [Runtime complexity](complexity.md), [implementation notes](complexity-notes.md) | Big-O costs for all functions, including unchanged exports; baseline versus proposal targets |

Notation is documentation shorthand, **not Hiko syntax**:

- `O<T>` is `T Option.option`; `R<T, E>` is `(T, E) Result.result` from Std.Result.
- `same` keeps the baseline signature. `source-private` hides a public helper; `removed` names
  the replacement, with no compatibility shim.
- `effect E of P => R` means the effect keeps payload `P` and its handlers resume with `R`. Hiko
  infers resume types; wrapper and handler annotations enforce `R`.
- The native column lists direct baseline references; `—` does not mean no host work.

## Cross-cutting contract

These apply the existing [error-handling](../../language/error-handling.md),
[numeric](../../language/numerics.md#arithmetic-semantics) and
[resource-limit](../../architecture/execution-bounds.md#resource-limits-and-what-they-bound) rules:

1. Absence is Option; predicates may stay bool; recoverable validation, parse or operational
   failure is a module-owned `error` in Std.Result.
2. Successful empty values are not absence. Missing, null, empty and malformed stay distinct.
3. Capabilities, process quotas, allocation exhaustion, cancellation and invariant failures stay
   terminal, never Result errors. Fiber.join keeps its existing child-error contract.
4. No wrapper catches arbitrary VM errors, classifies by message text, grants authority, retries,
   prints an Err or unwraps a Result.
5. Callbacks remain ordinary calls; `same` never promises to catch their failures.
6. Existing widths, wrapping/saturation, IEEE behavior, quotas and guards stay where they are.

## New declarations

Each fallible owner gains its own `error` datatype; [boundaries](boundaries.md) defines the cases.

| Owner | New declarations/signatures |
|---|---|
| Option | `or_else : (unit -> O<'a>) -> O<'a> -> O<'a>`; `unwrap_or_else : (unit -> 'a) -> O<'a> -> 'a` |
| List/Bytes/String/Char/Int/Word/Float | Owner-specific `error` for the changed validation operations |
| Int32Error/Word32Error/RandomError | Companion `error` datatypes, keeping the opaque `t` signatures and representations |
| Time/Date | Owner-specific `error`; sealing uses a source-local representation, not a signature ([boundaries](boundaries.md#error-declarations)) |
| Env/Stdio/Filesystem/Exec/Regex | Owner-specific `error`; `Exec.status = Exited of int \| Signalled of O<int>` |
| Json | `error`; `path_part = Key of string \| Index of int` |
| JsonReader | `error` with typed reason and absolute byte offset where available |
| Format/Log/Report | Owner-specific `error`; Log keeps `Error` as a level constructor |
| Fiber | `child_error = BuiltinFiber.error` with its five constructors re-exported; `error` wraps Child/InvalidCount/EmptyInput |
| Config/S3/SQS/CloudWatch/Issue/Client | Owner-specific `error` with named cause types |
| Client | `json` aliases the runtime-owned JSON type, so HTTP-only builds need no Std.Json |
| Issue | Opaque `update`; `update_spec` builds it from an action list |

No automatic propagation, record syntax or nominal bucket-name model is introduced.

## Decisions for review

Each migration ships with its caller updates, without panic-based legacy aliases.
#279 settled data-last `List.nth` (index before list) and `Option.get_or`
(default before option). Remaining choices in this proposal include:

- removing redundant numeric `checked_*` aliases; checked float-to-int rounding;
- strict byte slicing and UTF-8 decoding;
- a trailing lone `%` in Format becomes `UnknownSpecifier` (today it prints literally);
- sealed Date/duration construction, with Date field getters staying total;
- parsed-value JSON lookup instead of text queries;
- a structured, ordered, non-atomic Github update (today: one batched edit, then close/reopen);
- private implementation helpers and three companion error namespaces.

Before runtime work, the #272 plan must also close the resolved-export comparison and the native
admission/charging details in [boundaries](boundaries.md).
