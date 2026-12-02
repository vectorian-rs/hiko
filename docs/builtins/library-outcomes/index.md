# Library outcome contracts — proposal for #272

**Design proposal, not implemented or approved API.** This is the reviewable contract matrix for
[#272](https://github.com/vectorian-rs/hiko/issues/272), not its implementation PR or Gate 1 approval.
Merging these documents does not change a signature, capability, pin, encoding or runtime behavior.
Implementation still waits for #258 to merge and for a reviewed revision-specific plan approval.
Records/domain models (#273), sorting, Secrets Manager, live service calls and timing are excluded.

## Scope and baseline

Baseline: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`. The matrix accounts for **415 source-owned
export entries in 39 source modules**: 369 functions/values/constructors and 46 type/datatype/effect
entries. Same-spelling type/value names are separate entries (for example, `S3.client`).

The scope is Std, Http, Hash, Sre, Aws and Github source modules, including aliases and exported
helpers, not just doc-comment entrypoints. `FiberInternal` is public today despite its name.
Protected/native names are references and bridge obligations, not additional intended source exports.
Raw builtin registry coverage remains in the [builtin audit](../builtin-audit.md).

The baseline compiler also permits ambient/transitive visibility addressed by #258. This matrix
specifies the intended **source-owned** API; it does not endorse accidental ambient names as API.
Before #272 Gate 1, reconcile this declaration inventory with #258's resolved source interfaces and
its native provenance/feature profiles. That final exported-set comparison remains outstanding;
369 successful name/type probes are not a proof that every ambient binding was enumerated.

## Read the matrix

| Page | Modules |
|---|---|
| [Core](core.md) | List, Option, Either, Result |
| [Numeric](numeric.md) | Char, Int, Word, Float, Int32, Word32, Float32 |
| [Time/date](time-date.md) | Time, Date |
| [I/O](io.md) | Bytes, String, Env, Stdio, Filesystem, Path, Exec, System, Testing |
| [JSON](json.md) | Json, JsonReader |
| [Random/regex](random-regex.md) | Random, Regex |
| [Concurrency](concurrency.md) | Fiber and FiberInternal |
| [Formatting/logging](format-log.md) | Format, Log |
| [Reporting](reporting.md) | Sre.Health, Report, CloudWatchAlarms |
| [Extensions](extensions.md) | Hash, Http, Aws, Github |
| [Baseline behavior](baseline-behavior.md) | Current failure/absence patterns and deliberate deltas |
| [Basic rules](rules.md), [operational rules](rules-effects.md) | Per-row behavior/failure classifications |
| [Native boundaries](boundaries.md), [extension ABI map](native-extensions.md) | Error ownership, bridge shapes, effects, extension causes |
| [Checks](checks.md) | Executable type-probe method and proposed behavioral case families |
| [Coverage](coverage.md) | Source module/count manifest and audit limitations |

Notation is documentation shorthand, **not new Hiko syntax**:

- `O<T>` means `T Option.option`.
- `R<T, E>` means `(T, E) Result.result` using **Std.Result**, never a new result family.
- `same` preserves the baseline public signature, including polymorphism and documented aliases.
- `source-private` removes a currently accessible helper from the public interface; internal reuse
  is allowed. `removed` names the replacement; no compatibility shim is proposed.
- A type hidden by opaque ascription remains abstract even when its source implementation is a
  primitive. Baseline signatures are compiler displays, with fresh variables alpha-normalized.
- The native column lists **direct baseline references**, including types/constructors; `—` does
  not mean no host work. For example, Filesystem operations perform effects and `run` supplies
  native providers; Log and Sre also delegate through other functions. See the boundary map.

## Cross-cutting contract

1. Normal absence uses Option, predicates/end checks may remain bool, and recoverable validation,
   parse or operational failure uses a module-owned structured error in Std.Result.
2. Successful empty values are not absence. Missing/null/empty/malformed remain distinguishable.
3. Capabilities, current-process fuel/host-work/heap/I/O/resource quotas, allocation exhaustion,
   cancellation and internal invariant failures remain terminal, **not** ordinary Result errors.
   A child's failure observed through Fiber.join remains explicit data under that existing contract.
4. No wrapper catches arbitrary VM/String errors, guesses causes from rendered messages, implicitly
   grants peer capabilities, retries a service operation, prints an Err, or unwraps a result.
5. Caller-supplied callbacks remain ordinary calls. A callback can itself perform effects, fail or
   stop the process; `same` never promises to catch that. Eager values are not lazy callbacks.
6. Preserve existing widths, explicit wrapping/saturation, IEEE operations, quotas and 1e9 guards.
   Guards remain at their existing boundaries; no smaller test/calibration limit replaces them.

## New declarations accompanying the changed rows

Each fallible owner gains a distinct `error` datatype; the [boundary document](boundaries.md) specifies
its cases, the three companion namespaces needed for opaque APIs, and shared cause fields. These are proposals too, not missing baseline exports.

| Owner | New declarations/signatures |
|---|---|
| Option | `or_else : (unit -> O<'a>) -> O<'a> -> O<'a>`; `unwrap_or_else : (unit -> 'a) -> O<'a> -> 'a` |
| List/Bytes/String/Char/Int/Word/Float | Owner-specific `error` for the changed validation operations |
| Int32Error/Word32Error/RandomError | Companion `error` datatypes from the Int32/Word32/Random source files, preserving opaque `t` signatures and runtime representations |
| Env/Stdio/Filesystem/Exec/Time/Date/Regex | Owner-specific `error`; `Exec.status = Exited of int \| Signalled of O<int>` |
| Json | `error`; `path_part = Key of string \| Index of int` |
| JsonReader | `error` with typed operation reason and absolute input byte offset where available |
| Format/Log/Report | Owner-specific `error`; Log retains `Error` as a level constructor |
| Fiber | `child_error = BuiltinFiber.error`; constructor reexports RuntimeError, Cancelled, FuelExhausted, AlreadyJoined, HeapObjectLimitExceeded; public `error` wraps Child/InvalidCount/EmptyInput |
| Config/S3/SQS/CloudWatch/Issue/Client | Owner-specific `error`; named cause types in the boundary document |
| Client | `json` transparently aliases the runtime-owned JSON type, without requiring the Std.Json facade |
| Issue | Opaque `update`; `update_spec` constructs it from the existing action list |

No automatic Option/Result propagation, opaque representation unwrapping, record syntax or nominal
bucket-name model is introduced. S3 date/ARN fields remain optional strings until the domain plan.

## Decisions for review

Recommend the matrix as one canonical breaking migration: checked Result operations, data-last
List.nth (index before list), no panic-based legacy aliases; keep explicit fail-fast/test functions and deliberately eager combinators.
Specific choices needing maintainer acceptance include removing redundant numeric `checked_*`
aliases, strict byte slicing/UTF-8, checked float-to-int rounding, sealed Date/duration construction,
parsed-value JSON lookup, a structured Github update request, private implementation helpers, and
three companion error namespaces rather than extending signature syntax.

Review the API choices here before revising/approving #272. The implementation plan must also close
the resolved-export comparison, native budget/admission details and required lens findings. No
proposed behavior case is claimed PASS merely because its current type probe succeeded.
