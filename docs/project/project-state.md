# Project State

Snapshot: 2026-10-29. Version: 0.8.0. Last commit: `8b18b58` (2026-06-01).

This document records where Hiko stands against a narrowed focus. It is an
inventory and triage, not a plan that has been executed. Nothing listed as
"out of focus" has been removed yet.

## Delivery checkpoint (2026-11-08)

Merge status refreshed 2026-11-16 at `5f95feb`; the inventory below keeps its
snapshot date. Earlier paragraphs describe their recorded heads and attempts;
the [current closeout](#current-closeout-2026-11-16) distinguishes merged code
from outstanding acceptance.

[PR #221](https://github.com/vectorian-rs/hiko/pull/221) completed
[#183](https://github.com/vectorian-rs/hiko/issues/183) and merged at `e980d88`.
Its verified head passed 1,150 default and 1,217 all-features workspace tests,
lint and CI. Runtime-owned process result types are sealed; the documented
reaped-pid diagnostic limits remain.

[PR #222](https://github.com/vectorian-rs/hiko/pull/222) completed
[#184](https://github.com/vectorian-rs/hiko/issues/184) at `38fe092`. Its verified
head passed 1,154 default and 1,232 all-features tests, lint, CLI/mutation checks
and CI. JSON converters now use the protected runtime-owned datatype.

[#209](https://github.com/vectorian-rs/hiko/issues/209) merged in
[PR #223](https://github.com/vectorian-rs/hiko/pull/223) at `4c90f65`.
Shared Pi/Codex review skills merged in
[PR #224](https://github.com/vectorian-rs/hiko/pull/224) at `7f6ae6c`.
The research snapshots in PRs #195/#200 also merged.

[PR #225](https://github.com/vectorian-rs/hiko/pull/225) completed
[#214](https://github.com/vectorian-rs/hiko/issues/214) at `39e8e0e`:
threaded exec runs as cancellable runtime I/O and waits for child/reader cleanup.

[PR #226](https://github.com/vectorian-rs/hiko/pull/226) completed
[#196](https://github.com/vectorian-rs/hiko/issues/196) at `b367205`:
canonical script identity selects project authority, and execution requires a
runtime policy. Explicit config selects policy while imports keep the script lockfile.

[PR #227](https://github.com/vectorian-rs/hiko/pull/227) completed
[#204](https://github.com/vectorian-rs/hiko/issues/204) at `d14a867`:
the benchmark and software-developer profiles explicitly grant the full Fiber API.
Each PR passed acceptance checks, workspace tests with default/all features, lint,
selected reviews and all five CI jobs at its verified implementation head.
The three issues are complete and their claims are released.

[PR #229](https://github.com/vectorian-rs/hiko/pull/229) completed
[#187 rev 3](https://github.com/vectorian-rs/hiko/issues/187) at `82278ea`:
compilation reads verified sources without network access or cache writes;
explicit installation populates and repairs the cache, preserving pins when
registry metadata is unchanged.
Its verified head `40cb170` passed 1,190 default and 1,268 all-features workspace
tests, lint, four mutation checks, selected reviews and all five CI jobs.
The issue is complete and its claim is released.

[PR #231](https://github.com/vectorian-rs/hiko/pull/231) completed
[#210 rev 5](https://github.com/vectorian-rs/hiko/issues/210) and merged at `9dc93cd`:
package provenance travels through both compiler passes, import caches and
sealing inputs. The typed catalog supplies owner-relative `Proj`, nested-name and dependency
fixtures for the future cutover. Current public syntax and metadata formats
stay unchanged; [#186](https://github.com/vectorian-rs/hiko/issues/186) owns
their activation and the repository migration.
Its verified head `69a5609` passed acceptance/mutation checks, default/all-features
workspace tests, lint, selected reviews and all five CI jobs. The issue is closed.

[PR #233](https://github.com/vectorian-rs/hiko/pull/233) completed
[#185 rev 4](https://github.com/vectorian-rs/hiko/issues/185) and merged at `66f243a`:
a checked builtin/module inventory and thin Int/Float/Char/Word/Path/System
modules preserve current raw APIs and policy keys. Proposed keys remain inactive
for #186. Verified head `e66646e` passed acceptance, feature/register-VM matrices,
audit mutations, hash/pin/link checks, default/all-features workspace tests, lint,
selected independent reviews and all five CI jobs. The issue is complete and its
claim is released.

[PR #236](https://github.com/vectorian-rs/hiko/pull/236) completed
[#203 rev 3](https://github.com/vectorian-rs/hiko/issues/203) at `4e0bcd6`:
List, Result and Log traversals use bounded call stack with preserved callback
and error ordering. Verified head `aed242e` passed 100k scale, charged-work
growth, explicitly separate 1k quota observations, mutations, default/all-features
workspace tests, lint, selected reviews and all five CI jobs. Heap observations
are estimated retained bytes, not RSS or proven minimum limits. The issue is
complete and its claim is released.

[PR #237](https://github.com/vectorian-rs/hiko/pull/237) completed
[#202 rev 2](https://github.com/vectorian-rs/hiko/issues/202) at `2a9c753`:
pattern usefulness and expanded alias copies share the cumulative type-work
budget, with a whole-row wildcard cutoff and first construct/span preservation.
Verified head `2813f72` passed all five hosted CI jobs: default/all-features
workspace tests and lint. Local full-workspace checks were at `945dfa5`;
later exact-span/paid-append changes received focused checks and independent
delta reviews. Final cleanup checks covered full type-checker tests in default
and check-generalization modes, filtered compiler import controls, clippy and
formatting, not new full local workspace or compiler suites. The cleanup preserves
work charges, source spans and APIs, with nonempty-tail zero/one-short/exact
charge and shape controls. Work units are not CPU/RSS bounds
or coverage of every compiler pass; [#205](https://github.com/vectorian-rs/hiko/issues/205)
retains the other-pass inventory. The issue is complete and its claim is released.

[PR #239](https://github.com/vectorian-rs/hiko/pull/239) completed
[#232 rev 1](https://github.com/vectorian-rs/hiko/issues/232) and merged at
`84f6709` on 2026-11-11. The default-off `heap-metrics` feature exports untimed
allocation counts and per-heap peak retained-byte estimates under the
[heap-metrics contract](../architecture/execution-bounds.md#untimed-heap-metrics).

[PR #240](https://github.com/vectorian-rs/hiko/pull/240) completed
[#215 rev 2](https://github.com/vectorian-rs/hiko/issues/215) and merged at
`ede82e7` on 2026-11-11. Owned bulk Fiber joins use bounded admission/storage,
indexed completion and ordered results; semantics are defined by
[owned bulk joins](../architecture/runtime.md#owned-bulk-joins).

Both final heads (#239 `55637d6`, #240 `ca52667`) passed all five hosted CI
jobs after review cleanups; the full local workspace checks and independent PM
reviews were at the earlier heads (#239 `163b6fd`, #240 `ab0915f`), not re-run
at the final heads. Both issues are complete and their claims are released.

[#201 rev 4](https://github.com/vectorian-rs/hiko/issues/201)'s implementation
cap expired, and the explicitly requested
[AC measurement](https://github.com/vectorian-rs/hiko/issues/201#issuecomment-6794278131)
on an unfrozen interim snapshot failed one of twelve A2 cells against the 1.10
limit, under elevated load and with register stack fallback as recorded limits.
The maintainer then authorized merging the implementation with A2 deferred:
[PR #243](https://github.com/vectorian-rs/hiko/pull/243) subsequently merged
at `a9501fe` on 2026-11-11, with final head `bf2c5ee`. Its rebased work is on
`main` and the PR carries the review record; the earlier interim measurements
are not relabeled as final-head results.
[#242](https://github.com/vectorian-rs/hiko/issues/242) tracks closing the
sliced-boundary overhead gap with a load-bounded final measurement.

An earlier [#198 rev 5](https://github.com/vectorian-rs/hiko/issues/198)
implementation window expired on 2026-11-11 without a freeze or PR. A
separately authorized
recovery produced [PR #244](https://github.com/vectorian-rs/hiko/pull/244),
which the maintainer merged at `986cff1` on 2026-11-11, with final head
`1382b24`. The
[exact-commit measurement gate](../architecture/performance.md#exact-commit-vm-gate)
is now implemented on `main`. The recovery's real gate attempts — a
supported-host run, a same-commit self-comparison and a slowdown negative
control — were refused on bounded-load failures or left incomplete by a
physical AC-to-battery transition. Earlier workspace checks and the timeout
fix review ran at earlier heads; neither they nor the merge supply the
measurement evidence. Later successful certification is recorded in the
[current closeout](#current-closeout-2026-11-16); the earlier refusals remain
historical evidence, not successful runs.

[PR #246](https://github.com/vectorian-rs/hiko/pull/246) completed
[#245](https://github.com/vectorian-rs/hiko/issues/245) and merged at `c0ad09c`
on 2026-11-12, with final head `5e0e15d`. Both Fiber error fixtures use the
shared test-only blocking backend and lifecycle reports; production scheduling
and the ordinary immediate mock remain unchanged. All five final-head hosted
checks passed. Local workspace checks, repeated fixture checks and the agent's
independent implementation review were at earlier head `704274c`, not rerun
at `5e0e15d`. Later external changes and CI are separate from that agent's
expired verification window. The original CI failure's precise cause remains
unproven; the demonstrated fixture race is fixed. The issue is closed.

The factual closeout [PR #248](https://github.com/vectorian-rs/hiko/pull/248)
merged at `b31997e` on 2026-11-12, with final head `7206f27`. Its earlier
independent review at `943088a` is not relabeled as a review of the later prose
changes. All five final-head hosted checks passed; neither this documentation
merge nor PR #246 supplies missing performance acceptance for #198 or #242.

### Current closeout (2026-11-16)

The following updates supersede earlier delivery-status statements, not their
retained evidence. Merging an implementation does not waive unmet acceptance.

- **#198, gate tooling:** implementation merged in PR #244. Subsequent real
  [self-comparison](https://github.com/vectorian-rs/hiko/issues/198#issuecomment-6834141272)
  passed all eight workload/profile cells, and the
  [slowdown negative control](https://github.com/vectorian-rs/hiko/issues/198#issuecomment-6834236720)
  correctly rejected the injected slowdown. The issue remains open pending
  reconciliation of these certification records with its stale body; a new
  run is not required merely to refresh that body. This does not certify other
  changes or erase prior refused attempts.
- **#242, sliced boundaries:** [PR #247](https://github.com/vectorian-rs/hiko/pull/247)
  merged at `f246684` on 2026-11-16, verified source head `7f7ed55`. The later
  [canonical-gate pass](https://github.com/vectorian-rs/hiko/issues/242#issuecomment-6838366061)
  is distinct from the original twelve-cell, nine-pair, no-warmup, 10% acceptance
  protocol. The plan owner and maintainer must reconcile that evidence or
  authorize the missing original-protocol measurement before closing #242.
- **#186, public cutover:** [PR #251](https://github.com/vectorian-rs/hiko/pull/251)
  merged at `da44ff6` on 2026-11-16, verified source head `6e15b8f`. Module-only
  builtins, policy-key migration and explicit per-package dependency allowlists
  are implemented. The
  [remaining boundary findings](https://github.com/vectorian-rs/hiko/issues/186#issuecomment-6888445426)
  concern ambient caller bindings, escaping local-package symlinks and sealing
  reached project modules. Script builds now [seal reached project sources](../language/imports.md#generated-artifacts). Full package isolation is not established. Ambient
  environment isolation needs a reviewed design/approval before implementation.
  Cross-cutover timing remains unmet after two load-refused authorized attempts;
  [attempt 2](https://github.com/vectorian-rs/hiko/issues/186#issuecomment-6894330367)
  produced no builds or timing rows. Final independent reviews also remain open.
- **#206, allocation safepoints:** [PR #250](https://github.com/vectorian-rs/hiko/pull/250)
  merged at `5f95feb` on 2026-11-16, verified source head `03b127c`. Its
  [verification record](https://github.com/vectorian-rs/hiko/issues/206#issuecomment-6904810556)
  includes seven-family limit/fuel controls, under-reservation mutations, VM
  default/register/all-features and workspace default/all-features tests, lint
  and five passing CI jobs. Separate
  [untimed evidence](https://github.com/vectorian-rs/hiko/issues/206#issuecomment-6906372730)
  passes fourteen comparisons against original #201 baseline `a9501fe`: seven
  frozen fixtures in both profiles have identical absolute estimated lifetime
  peaks, with zero setup peaks. These are not RSS or timing results. Required
  counter-free timing and author-independent reviews remain outstanding;
  self-review is not a substitute.

Remaining plans and trackers have no blanket implementation approval:

| Issue | Next action and remaining work |
| --- | --- |
| [#155](https://github.com/vectorian-rs/hiko/issues/155) | Refresh/review rev 6 against current main and obtain Gate 1 before scalar/allocating register coverage, differential/fuzz/GC tests and both-mode performance evidence. |
| [#207](https://github.com/vectorian-rs/hiko/issues/207) | Resolve virtual frame/structural-limit behavior, fuel/checkpoint/span mapping and eligibility/cap decisions; review the revised plan before Gate 1. No inlining implementation is authorized by its older weighting decision. |
| [#205](https://github.com/vectorian-rs/hiko/issues/205) | Refresh the finding-to-owner ledger: repeated JSON parsing, UTF-8 prefix scans, urgency sorting, residual compiler scans/clones and uncharged passes each need a narrow child or an explicit measured accepted bound. #206 is merged, not fully accepted. |
| [#213](https://github.com/vectorian-rs/hiko/issues/213) | Reconcile roadmap checkboxes/claims with these merges and evidence; do not mark unresolved acceptance complete or create duplicate implementation PRs for merged code. |

No issue is closed or acceptance waived by this documentation update. Fresh
measurement attempts require explicit bounded authorization; expired grants and
failed/refused histories are not reset. Keep unrelated implementation concerns
in focused, unstacked PRs rather than a blanket optimization batch.

[Roadmap #213](https://github.com/vectorian-rs/hiko/issues/213) tracks current
delivery and evidence. The inventory below retains its original snapshot.

## JSON delivery closeout (2026-11-29)

This JSON-only update supersedes the older JSON delivery status, not unrelated
acceptance gaps or historical evidence.

- [#264](https://github.com/vectorian-rs/hiko/issues/264): the owned-DOM spike
  was NO-GO; the replacement forward reader merged in
  [#267](https://github.com/vectorian-rs/hiko/pull/267) at `e416633`, final
  source `b37e5ba`. Final hosted results were four successes and one cancelled
  macOS all-feature job, not five passes.
- [#265 rev 4](https://github.com/vectorian-rs/hiko/issues/265):
  [#269](https://github.com/vectorian-rs/hiko/pull/269) merged at `0196416`,
  verified source `86c280e`. The default-off, capability-gated
  [forward reader](../rnd/json-reader.md) accounts native payloads, retains
  roots across GC, admits actual output sizes and releases closed resources.
  All 15 final local jobs and five hosted checks passed at that source;
  final focused checks also passed. The original output-bound bug and withdrawn
  Ready remain in the review history. Reviews were SELF, not independent
  acceptance. The implementation claim is released.
- [#266](https://github.com/vectorian-rs/hiko/issues/266): revise completion
  around the delivered reader, not an unimplemented `JsonDoc`. Approved rev2
  adds `read_json_text`, an independent selected-value source copy, with the
  existing grant and actual-size output admission. Existing scalar/string outputs
  already detach. The same focused PR carries untimed evaluation methodology and
  this closeout; timing/calibration and rollout remain separately gated.
- Parent [#256](https://github.com/vectorian-rs/hiko/issues/256) stays open.
  Untimed counters and CI do not establish speed, calibrated work, full
  conformance or a physical-memory/RSS bound. Comparative measurement and
  rollout acceptance remain outstanding; timing needs fresh bounded approval.

## Immutable dictionaries (2026-12-18)

[PR #367](https://github.com/vectorian-rs/hiko/pull/367) merged at `456e795`,
completing [#302](https://github.com/vectorian-rs/hiko/issues/302) on main.
[Std.Dict](../../libraries/Std-v0.1.0/modules/Dict.hml) provides persistent
String-keyed dictionaries with ascending UTF-8 byte traversal. See the
[verification scope](../../verification/hiko-dict/README.md) for what the
model and bounded Rust checks establish.

## Focus

Hiko is being refocused on three things:

1. **Minimal language.** A small, strict, statically typed ML core anchored in
   Core SML.
2. **Efficient bytecode and VM.** A compact instruction set, a verifier, and a
   predictable interpreter.
3. **Security.** Capability-gated host access, fail-closed resource limits,
   bytecode verification, and verified module loading.

The **effect system** is the research part of the language. It stays in the
tree as a small, isolated experiment, not a stable surface. The supported uses
are providers and aborts; generators and state use closures (decided
2026-10-30).

Everything else (cloud providers, agent harness, editor tooling, demos) is
either supporting tooling or out of focus. See [Inventory](#inventory).

## Health

| Check                    | Result                                                                                                                                                                                                                                                                     |
| ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `cargo test --workspace` | All pass with no network and no module server (829 tests after PR B). |
| Module resolution in tests | Tests resolve lockfile packages (`Std`, ...) from `libraries/` on disk via `ModuleLoaderOptions::local_package_root`, still verified against `hiko.lock.toml` BLAKE3 hashes. Cache writes go to a temp dir, never `~/.hiko/lib-cache`. |
| `unsafe`                 | None in `hiko-vm/src`. Only in the allocation-counting benchmark example.                                                                                                                                                                                                  |
| Rust tests               | About 795 `#[test]` functions, plus golden/run/error tests under `tests/`.                                                                                                                                                                                                 |

Size by crate (lines of Rust):

| Crate               | Lines   | Role                                                             |
| ------------------- | ------- | ---------------------------------------------------------------- |
| `hiko-vm`           | ~22,400 | VM, verifier, GC, runtimes, builtins, config/policy              |
| `hiko-syntax`       | ~6,200  | Lexer, parser, desugar, const folding, formatter, pretty printer |
| `hiko-compile`      | ~3,300  | AST to bytecode, module loader                                   |
| `hiko-types`        | ~2,900  | HM inference, exhaustiveness                                     |
| `hiko-cli`          | ~2,100  | `run`, `check`, `fmt`, `lock`, `hash`                            |
| `hiko-builtin-meta` | ~1,900  | Builtin signatures, internal module sources                      |
| `hiko-docgen`       | ~1,200  | HTML docs for libraries                                          |
| `hiko-common`       | ~80     | Shared hash/HTTP helpers                                         |

## Language

### Implemented

- Strict evaluation, lexical scope, closures, recursion, tail calls.
- Hindley-Milner inference with the value restriction.
- Types: `int` (i64), `word` (u64), `float` (f64, IEEE 754 double), `bool`,
  `char` (Unicode scalar value), `string` (UTF-8), `unit`, `bytes` (raw byte
  sequence), tuples, lists, `datatype` with type parameters.
- Arithmetic and comparison operators work on `int`, `float` and `word`; the
  compiler decides the type from the program, and an operand type nothing
  decides is an error, never a default (see `docs/language/numerics.md`). `^`
  for strings.
- `fun` with clauses, `and` for mutual recursion, `fn`, `let`, `case`, `if`.
- Pattern matching with compile-time exhaustiveness and redundancy checks.
- `|>` pipeline, desugared to application.
- Minimal modules: top-level `structure`, `signature`, opaque ascription `:>`,
  transparent ascription `:`, qualified names.
- Imports: `use "./path.hml"` for local files and `import Package.Module` or
  `import Package.Module (a, b)` for named modules.

### Deliberately absent

- Functors, `open`, `where type`, sharing, nested modules, first-class modules.
- SML exceptions (`exception`, `raise`, `handle` for exceptions). Errors use
  `Result`, `Option`, `panic`, and effects.
- `ref` cells and mutable state.
- Records and record row inference.

### Open language questions

- Records: [`sml-deltas.md`](../language/sml-deltas.md) defers them. A minimal
  language without records forces tuples or single-constructor datatypes for
  every struct-like value. This is a real usability gap.
- Mutable state: no `ref` means no in-place algorithms. This is consistent with
  the focus, but it should be a stated decision, not an omission.
- Formal definition: [`definition.md`](../language/definition.md) is a short
  draft. A minimal language is a good candidate for a complete static and
  dynamic semantics.

## Bytecode

Source: `crates/hiko-compile/src/op.rs`, `crates/hiko-compile/src/chunk.rs`.

- Stack-based, one byte per opcode, 77 opcodes (numbered 0 to 78; 44 and 55
  are unused).
- Operands are inline `u8`, `u16`, or `i16`. Jumps are relative `i16`.
- `CompiledProgram` holds the main `Chunk`, `Arc<[FunctionProto]>`, effect
  metadata, and the global table (the VM name of each global slot).
  `GetGlobal` and `SetGlobal` take a slot. Each `FunctionProto` records name, arity, capture count, and
  maximum local slots. Child processes share the program through `Arc`.
- Each `Chunk` holds code bytes, a constant pool (int, float, word, string,
  char), and an offset-to-span table.

| Group     | Opcodes                                                                                                |
| --------- | ------------------------------------------------------------------------------------------------------ |
| Constants | `Const`, `Unit`, `True`, `False`                                                                       |
| Variables | `GetLocal`, `SetLocal`, `GetLocal0-3`, `SetLocal0-3`, `GetUpvalue`, `GetGlobal`, `SetGlobal`, `Pop`    |
| Int       | `AddInt`, `SubInt`, `MulInt`, `DivInt`, `ModInt`, `Neg`, `LtInt`, `GtInt`, `LeInt`, `GeInt`            |
| Float     | `AddFloat`, `SubFloat`, `MulFloat`, `DivFloat`, `NegFloat`, `LtFloat`, `GtFloat`, `LeFloat`, `GeFloat` |
| Word      | `AddWord`, `SubWord`, `MulWord`, `DivWord`, `ModWord`, `LtWord`, `GtWord`, `LeWord`, `GeWord`          |
| Other     | `Eq`, `Ne`, `Not`, `ConcatString`                                                                      |
| Data      | `MakeTuple`, `GetField`, `GetField0-1`, `MakeData`, `MakeCons`                                         |
| Control   | `Jump`, `JumpIfFalse`, `JumpIfNotTag`, `JumpIfNotEq`, `JumpIfEq`, `JumpIfNot{Lt,Gt,Le,Ge}Int`, `Panic`, `Halt` |
| Calls     | `MakeClosure`, `MakeRecClosures`, `Call`, `TailCall`, `CallDirect`, `TailCallDirect`, `Return` |
| Effects   | `InstallHandler`, `Perform`, `RemoveHandler`                                                           |

### Bytecode observations

- Opcode numbering has gaps in grouping (`CallDirect` = 57 sits after
  `RemoveHandler` = 56, `GeWord` = 59 is separated from the other word
  comparisons). This is harmless, but a cleanup pass could renumber opcodes by
  group before any bytecode format is considered stable.
- There is no serialized bytecode format or version tag. Bytecode only exists
  in memory after compilation.
- Equality (`Eq`, `Ne`) is structural and generic. There are no specialised
  int/char equality opcodes, so every equality test goes through the generic
  path.
- Constructor patterns test the tag with one `JumpIfNotTag`. The condition of
  an `if` that compares two values with `=`, `<>` or an int comparison is one
  compare-and-branch instruction, and so is a literal pattern. Float and word
  comparisons in conditions are still a compare followed by `JumpIfFalse`.

## VM

Source: `crates/hiko-vm/src/vm/`, `value.rs`, `heap.rs`, `verify.rs`.

### Implemented

- `Value` is a 16-byte `Copy` enum: `Int`, `Word`, `Pid`, `Float`, `Bool`,
  `Char`, `Unit`, `Heap(GcRef(u32))`, `Builtin(u16)`.
- Heap objects: `String`, `Tuple`, `Data { tag, fields }`,
  `Closure { proto_idx, captures: Arc<[Value]> }`, `Bytes`, `HostHandle`,
  `Rng`.
- Dispatch is a `match` loop in `vm/dispatch.rs`. All operand reads are
  bounds-checked. Truncated bytecode is a runtime error, not a panic. Call
  frames and handler frames have fixed caps.
- GC: per-process mark-and-sweep, worklist marking, free-list reuse, adaptive
  threshold. Roots are stack, frames, handlers (including hidden ones), globals,
  and the string cache.
- Execution: `run()` (unbounded unless fuel is set) and `run_slice(reductions)`,
  which returns at `Done`, `Failed`, `Cancelled`, `Yielded`, `Spawn`, `Await`,
  `WaitAny`, or `Io`.
- Process creation: about 0.4 µs and 7 allocations per spawn, with or without
  a filesystem policy (October 2026, #104 and #124; see
  [`performance.md`](../architecture/performance.md)).

### Efficiency gaps

- Spawning trivial children in sequence gets slower with more workers (22 ms
  at 1 worker, 87 ms at 8 for 6,000 children): the scheduler wakes a worker
  per enqueue. CPU fan-out scales 4.9x at 8 workers.
- `bun scripts/bench.ts` runs a reproducible benchmark set, and
  [`performance.md`](../architecture/performance.md) records a baseline.
  Results are not yet tracked automatically over time.

## Security

### Implemented

| Layer                | What it does                                                                                                                                                                                                                                                           |
| -------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Two-tier gating      | A Cargo feature compiles a builtin in. A runtime policy (`VMBuilder` config, `*.policy.toml`) must also enable it. Disabled builtins are not callable.                                                                                                                 |
| Filesystem           | Per-builtin allowed `folders`. Access goes through `cap_std`, so paths cannot escape the granted directories.                                                                                                                                                          |
| HTTP                 | Per-builtin `allowed_hosts`.                                                                                                                                                                                                                                           |
| Exec                 | Explicit `allowed_commands`, or argv rules that fix the arguments (AE). No shell. Resolved paths are cached and re-validated.                                                                                                                                                                                     |
| Resource limits      | `max_fuel`/`max_work`, `max_heap`, `max_memory_bytes`, `max_host_work`, `max_io_bytes`, `max_host_resources` plus per-kind caps. Fuel, memory, I/O, host work and host resources are shared by a process tree; `max_live_processes`, `max_spawns` and `max_message_bytes` bound spawning and values sent between processes. Exhaustion is a controlled runtime error. Type checking has its own work limit, `max_type_work`. See [`execution-bounds.md`](../architecture/execution-bounds.md).                           |
| Bytecode verifier    | Runs before execution. Checks opcode decoding, operand bounds, constant/function/upvalue/local indexes, jump and handler targets on instruction boundaries, stack depth on all reachable paths, effect tags. See [`verification.md`](../verification/verification.md). |
| Process isolation    | Per-process heap. No pointers between heaps. Values cross boundaries only as `SendableValue`.                                                                                                                                                                          |
| Module integrity     | Manifest (`hiko.toml`), lockfile (`hiko.lock.toml`) with BLAKE3 hashes, `lock verify`, content-addressed cache, policy check before download.                                                                                                                          |
| Builtin shape checks | `shape_check.rs` verifies at runtime that builtin results match their declared signatures (#76 class of bug).                                                                                                                                                          |
| Formal models        | TLA+ for process lifecycle, threaded scheduler, cancellation/I/O race, `wait_any`, numeric width semantics. Quint ports partly lag.                                                                                                                                    |

### Security gaps

- **Verifier scope.** It does not prove value types, field presence, data tag
  ownership, callee callability, or arity for indirect calls. These are runtime
  checks. A typed bytecode verifier (or type-preserving compilation evidence)
  would be the strongest addition for the focus.
- **Fuzzing is young.** The parser, type checker, verifier, and run-config
  parser have fuzz targets (#143, see `docs/verification/verification.md`),
  but they do not run in CI. The `SendableValue` decoder, the lockfile parser,
  and filesystem path handling have none.
- **Non-preemptive host calls.** Slices bound opcode dispatch only. A builtin,
  a sync host call, or a GC cycle runs to completion once entered.
- **Coarse I/O limits.** One global `max_io_bytes`. No per-operation limits
  (#75).
- **Policy verbosity.** Each builtin needs its own `[capabilities.x.y]` table
  (74 tables in the full example). There is no grouping or default-deny summary
  view, so policies are hard to review.
- **Test dependency on a local server.** See [Health](#health).

## Effects (research)

### Implemented

- `effect E of t`, `perform E v`,
  `handle e with return x => ... | E x k => ...`, `resume k v`.
- Static checks: declared effects only, payload types match, `k` has type
  `effect-result -> handled-body-result`, handler arms agree on result type.
- Two clause forms (#121), described in
  [`effects.md`](../language/effects.md):
  - **Provider:** every path ends in `resume k e`. The clause is a closure that
    runs at the perform site with its handler hidden; its value is the result
    of `perform`. No allocation per request, constant stack.
  - **Abort:** the clause does not use `k`. `perform` unwinds to the handler.
- `k` is not a value. Any other use is a compile error with a source location.
- The threaded runtime's I/O suspension is a separate mechanism and does not
  use effect handlers.

### Decided

- **Scope (2026-10-30).** Effects keep two uses: providers and aborts.
  Generators and state use closures and ordinary arguments; the examples and
  docs were converted. Measured on a debug build: summing a 100,000-item
  effect generator overflowed the stack after 25.8s, the closure version took
  1.6s.
- **First-class continuations removed (#121).** `Resume`, `Continuation` and
  the deep/shallow rule from #119 are gone. Release build, main vs #121: a
  provider loop overflowed the stack between 10,000 and 30,000 requests on
  main and runs 1,000,000 requests in 0.29s with #121. A request performed 200
  frames deep, 20,000 times: 0.63s on main, 0.48s with #121. Abort benchmarks
  are unchanged.

### Open research questions

These are the questions the research track should answer, in rough order:

1. **One-shot or multi-shot.** Answered (#121): neither. `k` is not a value.
2. **Deep or shallow.** Answered (#121): a provider stays installed for later
   requests (deep) and runs with its handler hidden.
3. **Effect rows in types.** Function types do not record effects, so
   unhandled effects are runtime errors (#48).
   [`effects-design.md`](../rnd/effects-design.md) lists strategies A to F.
4. **Effects and capabilities.** Whether host capabilities become effects
   handled by the runtime, so a policy is a top-level handler. This is the
   point where the research track meets the security focus.
5. **Resume cost.** Answered (#121): a provider clause runs at the perform
   site, so nothing is copied, and it uses constant stack (#29).
6. **Verifier support.** The verifier checks effect tags and stack depth only.
   A protocol-level check is still open.

## Inventory

Classification of each part of the repo against the focus. "Out of focus"
means a candidate to move to a separate repository or delete. No action has
been taken.

### Crates

| Crate               | Class        | Notes                                                                                                                    |
| ------------------- | ------------ | ------------------------------------------------------------------------------------------------------------------------ |
| `hiko-syntax`       | Core         | Lexer, parser, desugar and constant folding. No tree-sitter dependency (`7b7e930`).                                      |
| `hiko-types`        | Core         |                                                                                                                          |
| `hiko-compile`      | Core         | Also contains the HTTP module loader behind `loader-integrity-blake3`.                                                   |
| `hiko-vm`           | Core         | Also contains all builtin domains, the threaded runtime, and the async I/O backend. Largest cleanup target.              |
| `hiko-cli`          | Core         | Default features leave out regex, JSON and dates; `builtin-all` enables every builtin (#141).                           |
| `hiko-builtin-meta` | Core         | Embeds Hiko source for internal modules such as `Filesystem`.                                                              |
| `hiko-common`       | Core         |                                                                                                                          |
| `tree-sitter-hiko`  | Tooling      | Editor support. Used by `hiko-docgen`.                                                                                   |
| `hiko-ext-github`, `hiko-ext-aws` | Extension | Under `extensions/`. Linked into the separate `hiko` distribution by `ext-github` and `ext-aws` (#324). |
| `hiko-docgen`       | Tooling      | Generates the HTML under `libraries/`.                                                                                   |

### Builtin domains in `hiko-vm`

| Domain                                                | Class             | Notes                                                                                                |
| ----------------------------------------------------- | ----------------- | ---------------------------------------------------------------------------------------------------- |
| stdio, convert, string, math, bytes, numeric, testing | Core              | Pure or minimal host access.                                                                         |
| filesystem, exec, env, process, path, time, random    | Security showcase | These are what the capability model protects. Keep, but they are the main fuzzing and audit targets. |
| http                                                  | Security showcase | Host allowlist. Also the module loader transport.                                                    |
| json, regex, date                                     | Library           | Non-default since #141; in `builtin-all`. `hash` stays default: the module loader links `blake3`.    |

### Runtime

| Part                                                          | Class           | Notes                                                                                                |
| ------------------------------------------------------------- | --------------- | ---------------------------------------------------------------------------------------------------- |
| Single-threaded runtime                                       | Core            |                                                                                                      |
| Threaded runtime (`threaded.rs`, `threaded/`)                 | Decision needed | Most of the TLA+ work targets it. It is valuable for the isolation story but large for a minimal VM. |
| Structured concurrency (`spawn`, `await`, `wait_any`, cancel) | Decision needed | Core of the isolated-process design.                                                                 |

### Libraries (`libraries/`)

| Library                | Class        |
| ---------------------- | ------------ |
| `Std`                  | Core         |
| `Hash`, `Http`, `Sre`  | Library      |

### Top-level files and folders

| Path                               | Class           | Notes                                                                                                                           |
| ---------------------------------- | --------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| `initial.md`                       | Historical      | Original project brief. Could move to `docs/project/`.                                                                          |
| `_apalache-out/`                   | Generated       | Already in `.gitignore`. Safe to delete locally.                                                                                |
| `policies/`                        | Mixed           | `work-demo-*` are out of focus.                                                                                                 |
| `tools/`                           | Core            | `run_all.hml`, the test runner.                                                                                                 |
| `examples/`                        | Mixed           | Pruned to language, runtime and policy examples (#142). `examples/README.md` is the index.                      |
| `benchmarks/`                      | Core            |                                                                                                                                 |
| `specs/`                           | Core (security) |                                                                                                                                 |

## Documentation health

| Doc                                                      | Problem                                                                                                                                  |
| -------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `docs/language/imports.md`                               | "What Is Next" lists a configurable cache location. Check against the current loader before keeping it.                                  |
| `docs/verification/verification-status-20260428.md`      | Six months old. Several items it lists as gaps (local-slot checks) are now done per `verification.md`.                                   |
| `docs/rnd/`, `docs/prompts/`, `docs/builtins/parquet.md` | Agent and proposal material. Out of focus.                                                                                               |
| `docs/index.md`                                          | Says "Review snapshot: 2026-05-26".                                                                                                      |

## Issue triage

| Issue                                        | Class         | Status                                                                                       |
| -------------------------------------------- | ------------- | -------------------------------------------------------------------------------------------- |
| #48 Effect typing for provider and aborts    | Research      | Open. Merges #74; scoped to the two clause forms from #121.                                  |

Closed since the first snapshot: #54 (cache directory), #59 (sealed
`build-vm` artifacts, #145), #12 (`Arc<str>` strings, #125), #25 (Loom
tests, #103), #29 and #30 (effects, #121), #40, #47, #81 and #82 (#104), #55
(manifest and lockfile), #75 (host-work calibration, #129), #80 (tree-wide
host resource limits, #128), #10 (the isolated-process runtime it tracked is
built), #74 (merged into #48). Closed as out of focus: #53, #56, #57 (harness)
and #85 (Pi agent runtime, not in this repo). Not covered by #75's closing: tail-latency
percentiles are not measured; `bun scripts/bench.ts` reports means, minimums and
maximums.

## Suggested cleanup order

1. Done: the tests do not need a local HTTP server. The VM tests read `Std`
   from `libraries/` (`782e44b`), and the sealed `build-vm` tests do too
   (#157). Checked by running the workspace tests with port 8000 blocked and
   an empty `HOME`.
2. Done: effects reduced to provider and abort clauses (#121).
3. Done: #80, #54 and #55 are closed, as are the out-of-focus issues.
4. Done: removed the harness and Hashline (#138, #139), and AWS and GitHub
   with their policies, examples and libraries (#140). GitHub and AWS came
   back as extension crates under `extensions/`, outside the default build
   (#147, [extensions.md](../architecture/extensions.md)).
5. Decide on the threaded runtime and structured concurrency.
6. Done (#141): `json`, `regex` and `date` are non-default. The default `hiko-cli`
   release binary went from 8,973,664 to 6,743,280 bytes (−25%) and from 159 to
   153 crates (macOS arm64). `hash` stays, because the module loader already
   links `blake3`. AC (#148) then dropped `url` (the HTTP allowlist now uses
   the client's own URL parser) and `dryoc` (`random` uses `getrandom`):
   6,743,280 to 6,449,888 bytes (−4.4%), and 45 fewer crates, 133 to 88 by
   default and 138 to 93 with `builtin-all` (unique packages in
   `cargo tree -p hiko-cli -e normal,build`).
7. Done (`7b7e930`): `hiko-syntax` no longer depends on tree-sitter.
8. Done: the README calls handlers deep and gives `http_get`'s real type.
   #158 also corrected the opcode count (79) and the builtin table's types.
9. Done: fuzz targets for the parser, type checker, verifier, and policy
   parser (#143).
10. Continue the effects research track with question 3 (effect rows).
