# Verification Status

This document summarizes Hiko's current verification coverage. It is a status
and routing document, not a claim that the VM or runtime are fully verified.

Hiko currently has four complementary verification layers:

1. the Rust bytecode verifier in `hiko-vm`,
2. Rust unit/regression tests around runtime and VM invariants,
3. Loom models that explore thread interleavings of the threaded runtime's
   real code, and
4. formal models under [`specs/`](../../specs).

For a point-in-time grade and reassessment prompt, see
[`verification-status-20260428.md`](verification-status-20260428.md).

The executable Rust implementation remains the source of truth. Formal specs
and docs should make intended behavior explicit and catch classes of bugs early,
but they do not replace tests against the real implementation.

## Definition coverage matrix

[`docs/language/definition.md`](../language/definition.md) is the entry point
for the future language/runtime Definition. The table below records which
Definition-level claims currently have verification evidence. "Modeled" means a
focused formal model exists; "tested" means Rust implementation tests cover the
claim; "partial" means important gaps remain.

| Definition area | Claim or invariant | Verification evidence | Status | Remaining gap |
|---|---|---|---|---|
| Core bytecode execution | Malformed bytecode should be rejected before execution when structural errors are knowable; semantic/value errors should fail as controlled runtime errors. | Bytecode verifier in [`crates/hiko-vm/src/verify.rs`](../../crates/hiko-vm/src/verify.rs) plus verifier and VM dispatch regression tests. | Tested / specified | Value types, indirect-call callable checks, field presence, data-tag ownership, and resource safety are runtime-guarded or out of verifier scope by design. |
| Process lifecycle | Spawn, await, await-result, cancellation, I/O blocking/completion, parent-exit cleanup, and deadlock transitions follow the intended lifecycle model. | [`ProcessLifecycle.tla`](../../specs/tla/ProcessLifecycle.tla), configs, runtime tests, and runtime docs. | Modeled / partial implementation evidence | TLA+ is a design model, not a refinement proof of Rust; Quint lifecycle port lags. |
| Threaded scheduler | No lost wakeup, no resurrection of a terminated process, tombstones bounded by live parents, no registration or cancel request left behind, single ownership of each process. | [`ThreadedSchedulerImpl.tla`](../../specs/tla/ThreadedSchedulerImpl.tla) (one table operation per step) with two negative configurations; [Loom models](#loom) of the real lifecycle code; runtime and scheduler tests. | Modeled / Loom-checked | The model is checked with 2 processes; 3 processes are out of reach for the current checker. Loom runs each race with a preemption bound of 3, and the worker loop, monitor loop and `run_to_completion` are not under Loom. |
| Cancellation and async I/O | A cancelled process should not be resurrected by a stale I/O completion. | [`CancelIoRace.tla`](../../specs/tla/CancelIoRace.tla), scenario file, runtime cancellation/I/O tests. | Modeled | More direct refinement tests against threaded runtime interleavings would improve confidence. |
| `wait_any` | When multiple requested children are ready, selection is deterministic and follows the caller's leftmost child order. | [`WaitAnyLeftmost.tla`](../../specs/tla/WaitAnyLeftmost.tla), scenario file, negative broken model, runtime tests. | Modeled | Continue aligning runtime edge-case tests with the focused model. |
| Numeric width semantics | Width-specific numeric modules preserve documented conversion, wrapping, saturating, checked, and Float32 boundary behavior. | [`NumericWidthSemantics.tla`](../../specs/tla/NumericWidthSemantics.tla), numeric module tests, [`docs/language/numerics.md`](../language/numerics.md). | Modeled / tested | Float32 model is symbolic; implementation tests remain necessary for concrete host behavior. |
| Capability and builtin boundaries | Host access happens only through registered, policy-gated builtins. | Builtin/domain tests, config parsing tests, capability-specific unit/regression tests, [`docs/builtins/builtin-domains.md`](../builtins/builtin-domains.md). | Tested / partial | Fuel/host-work accounting and some provider/security boundaries remain incomplete; see #63 and #75. |
| Resource limits | Fuel, heap, memory, and I/O limits should fail closed and report controlled errors. | VM/builtin resource tests and runtime error tests. | Partial | Builtin and async I/O host-work accounting is not complete. |

## Bytecode verifier

The bytecode verifier lives in
[`crates/hiko-vm/src/verify.rs`](../../crates/hiko-vm/src/verify.rs). VM
construction calls it before executing compiled programs. It reads
instructions through the shared decoder in
[`crates/hiko-compile/src/decode.rs`](../../crates/hiko-compile/src/decode.rs),
which `hiko disasm` also uses. With `register-vm`, the translator takes each
chunk's verified instructions as the chunk passes instead of decoding again.
`loading_checks_each_chunk_once` (`cargo test -p hiko-vm --lib`, with and
without `--features register-vm`) asserts one check per chunk at load.

### Stack analysis

After checking **all** instruction boundaries, including unreachable targets,
the verifier follows executable edges from the entry. It processes strongly
connected components in dependency order. Each acyclic instruction sees all
incoming depths before it is checked. Abort edges supply two extra slots;
provider slots are checked at the incoming depth. Terminal instructions stop
flow, including `Panic` despite its boundary-checked successor.

The verifier can [report a stack-draining cycle](../architecture/vm.md#stack-verification-at-load)
directly instead of waiting for an instruction to underflow.

### What it currently checks

The verifier is primarily a structural bytecode verifier. It currently checks:

- opcode bytes decode to valid `Op` variants,
- operands are not truncated,
- relative jumps land inside the chunk,
- retired opcodes 53, 54 and 56 are invalid; capture sources are `REC_CAPTURE_*` values
  (`MakeClosure` allows only upvalue and local),
- constant-pool index bounds for `Const` and `Panic`,
- string-constant requirement for `Panic`,
- global slot bounds for `GetGlobal` and `SetGlobal` (the program's global
  table),
- function-prototype index bounds for `MakeClosure`, `CallDirect`, and
  `TailCallDirect`,
- `MakeClosure` capture count matches the target function prototype,
- `GetUpvalue` references an existing capture in the current function,
- non-local `MakeClosure` captures reference an existing upvalue in the current
  function,
- relative jump targets stay within the chunk,
- jump targets point to instruction boundaries,
- stack depth does not underflow along reachable control-flow paths,
- no reachable cycle can decrease the stack depth on every lap,
- verifier stack-depth arithmetic does not overflow,
  and
- function chunks start with stack depth equal to function arity while the main
  chunk starts at depth `0`,
- `GetLocal` and `SetLocal` slot operands are within the main chunk's or
  function prototype's declared maximum local slot count, and
- local `MakeClosure` captures reference an existing local slot while non-local
  captures reference an existing upvalue in the current function, and
- `MakeRecClosures` creates at least one closure; each member has a valid
  function-prototype index and the prototype's capture count, and each capture
  is a known source (upvalue, local slot or group member) whose index is within
  the current function's upvalues, its local slots or the group size.

### What it does not currently prove

The verifier intentionally does **not** prove full runtime semantic safety. The
implementation does not prove or document the items below as verifier
guarantees, and several are explicitly runtime concerns:

- Runtime value type correctness.
  - For example, the verifier does not prove that `AddInt` receives two integer
    values.
- Tuple/data field validity.
  - For example, `GetField` reads the field operand, but it does not prove that
    the runtime value has that field.
- Data constructor/tag semantic validity.
  - `MakeData` reads a tag and arity, but it does not prove that the tag belongs
    to a known source-language constructor ABI.
- Indirect call target validity or type safety.
  - `Call` and `TailCall` check stack depth only; they do not prove that the
    callee is callable or that its arity matches.
  - Direct calls are more constrained because `CallDirect` and `TailCallDirect`
    reference known function prototypes.
- Host builtin semantic safety.
  - The verifier does not prove builtin argument types, host capability
    permission, filesystem safety, HTTP policy, exec policy, or other
    provider-specific safety properties.
- Reachability as a security guarantee.
  - Stack effects are propagated from the first instruction over control-flow
    successors. Structurally malformed but unreachable bytecode is still decoded,
    but stack rules are only meaningful for reachable control-flow paths.
- Termination.
  - The verifier does not prove that bytecode halts.
- Resource safety.
  - The verifier does not prove that memory or fuel limits will not be exceeded.

Indirect `Call` and `TailCall` callable-ness and arity failures remain runtime
errors.

## Formal specifications

Formal specs live under [`specs/`](../../specs). They are small bounded models for
specific runtime or semantic questions. They should be read as executable design
contracts and regression tools, not as full proofs of the Rust implementation.

### Integer ranges

Run `bun scripts/verify-ranges.ts` at the repository root. This is opt-in. Use
Bun 1.3.10, Cargo +1.99.1 with locked dependencies cached, Lean 4.35.0 with Lake,
and the Rust tla-checker 0.24.11 binary named `tla` (not Java TLC) on PATH. Select
installed toolchain binaries rather than auto-installing shims. The runner reports
failures by check and continues independent checks. No report, ignored test or
unrelated successful test substitutes for a required result.

**Mathematics.** [Ranges.lean](../../verification/hiko-ranges/Ranges.lean) models
all nonempty inclusive intervals within −2⁶³ through 2⁶³−1. The full interval is
top. Widening transports a member into a containing interval. Narrowing compares a
bounded value with a proper target and returns either a member or the original input.
Run `lake build` then `lake env lean Audit.lean` in
[verification/hiko-ranges](../../verification/hiko-ranges). The eight named reports
must be axiom-free or depend only on propext, Classical.choice and Quot.sound.

**Finite decisions.** From the root, run:

    tla specs/tla/IntegerRanges.tla --config specs/tla/IntegerRanges.cfg --allow-deadlock
    tla specs/tla/IntegerRanges.tla --config specs/tla/broken/IntegerRanges.cfg --allow-deadlock
    tla specs/tla/NumericWidthSemantics.tla --config specs/tla/NumericWidthSemantics.cfg --allow-deadlock

[IntegerRanges](../../specs/tla/IntegerRanges.tla) lists independent member sets for
all 15 intervals over {−2,−1,0,1,2}. The [positive config](../../specs/tla/IntegerRanges.cfg)
checks the 225 ordered containment pairs and widening of each contained member
inside invariants. Its 70 initial states are the five inputs × 14 proper targets,
not execution steps. There are no transitions. The [broken config](../../specs/tla/broken/IntegerRanges.cfg)
disables only the upper check. Require exit 1 and a NarrowingMatchesMembership
trace accepting −1 in [−2,−2]. Both runners check this specific first witness;
recheck trace order and formatting when changing checker versions. A parse error
is not a counterexample. The separate width model checks SafetyInvariant in two
states, not these range decisions or concrete Result constructors.

**Implementation examples.** Run the following filters; the runner checks individual
passing test names. The register comparison needs its explicit feature.

    cargo +1.99.1 test --locked -p hiko-types -p hiko-compile -p hiko-vm range
    cargo +1.99.1 test --locked -p hiko-vm natural_positive
    cargo +1.99.1 test --locked -p hiko-vm --features register-vm --lib checked_ranges_translate_and_agree

| Property | Lean theorem | TLA+ invariant | Rust witness | Limit |
| --- | --- | --- | --- | --- |
| Equal bounds, full Int | same_members, top_contains | ContainmentMatchesInclusion (includes finite top) | structural_equality_survives_exact_unification | Alias normalization and target rejection only tested |
| Containment | contains_iff, contains_refl, contains_trans | ContainmentMatchesInclusion | widening_is_directional_and_only_at_known_scalar_sites | No general subtyping |
| Widening | widen_value | WideningPreservesMembers | natural_positive_arithmetic_and_fiber_transfer | Not a representation proof |
| Checked decision | narrow_success | NarrowingMatchesMembership | checked_case_narrows_one_binder_and_preserves_input, checked_ranges_translate_and_agree | Register parity for one window |
| Original input, one evaluation | narrow_value (value only) | None for evaluation or binder payload | compile_range_pattern_checks_both_bounds_on_one_scrutinee, range_case_evaluates_once_and_preserves_values | Captured output on four calls; singleton extrema tested separately in the same VM test |
| Octet 255 + 1 | None | None | operators_use_int_without_narrowing_the_result, range_case_evaluates_once_and_preserves_values | Inferred Int and observed 256, not all arithmetic |

These are separate checks, not a proof of Rust, parser or VM equivalence. See the
[language contract](../language/numerics.md#integer-subranges). The full Hiko
harness below also checks unrelated models. Use tla-checker 0.3.9 for that run:
0.24.11 reports a liveness counterexample in WaitAnyLeftmostLive even when the
range and width checks pass.

### TLA+

Current TLA+ files:

- [`specs/tla/ProcessLifecycle.tla`](../../specs/tla/ProcessLifecycle.tla)
  with [`ProcessLifecycle.cfg`](../../specs/tla/ProcessLifecycle.cfg) and
  [`ProcessLifecycleLive.cfg`](../../specs/tla/ProcessLifecycleLive.cfg)
  - Semantic model of process lifecycle behavior.
  - Covers spawn, `await`, `await_result`, `wait_any`, cooperative
    cancellation, parent-exit scope cleanup, I/O blocking/completion, and
    deadlock detection.
  - This is the current formal source of truth for user-visible process
    lifecycle semantics.
  - `ProcessLifecycleLive.cfg` checks `CancelRequestedEventuallySettles` and
    `IoEventuallyCompletes`.
  - Terminal children stay in `procs` with explicit join state instead of
    mirroring the runtime's tombstones: the model describes what a parent can
    observe, not how the runtime stores it. Mailbox send/receive is not
    modeled; that surface no longer exists.

- [`specs/tla/ThreadedSchedulerImpl.tla`](../../specs/tla/ThreadedSchedulerImpl.tla)
  with [`ThreadedSchedulerImpl.cfg`](../../specs/tla/ThreadedSchedulerImpl.cfg)
  - Implementation model of
    [`threaded.rs`](../../crates/hiko-vm/src/threaded.rs) and its
    [`threaded/`](../../crates/hiko-vm/src/threaded/) modules. Each step is one
    operation on the shared process table, so the checker explores the same
    races the code has. Two workers and the I/O monitor are actors.
  - Covers the register/park/recheck wake protocol, `take_waiter`'s in-flight
    and stale cases, `finish_process` (tombstones, parent-gone reaping,
    `live`, scope-exit cancellation and reaping, wakeups), `cancel_pid` and
    `pending_cancels`, the VM cancel flag, raw and result awaits, `wait_any`,
    and I/O registration, completion and late completions. A process's
    children are `Process::children` in the code (`kids` in the model); there
    is no separate `child_parents` map.
  - Invariants: `NoLostWakeup` (once nothing can run, every process has
    terminated), `CleanAtQuiescence`, `NoResurrection`, `BoundedTombstones`,
    `PendingCancelsConsistent`, `RegistrationsConsistent`.
  - No liveness configuration. `NoLostWakeup` is the safety form of "a
    waiter is eventually woken": the model is finite, so a waiter that is
    never woken ends in a state where nothing can run. The liveness form
    needs weak fairness per actor (otherwise the I/O monitor may be starved
    while a process yields forever, which the runtime never does), and `tla`
    cannot evaluate `WF`.
  - With `MaxProcesses = 2`: 41,310 reachable states, 87,366 transitions,
    depth 50, no violations (6 minutes with `tla`).
  - Abstracts bytecode and values; the leftmost-winner rule of `wait_any` is
    `WaitAnyLeftmost.tla`'s job.

- [`specs/tla/CancelIoRace.tla`](../../specs/tla/CancelIoRace.tla) with
  [`CancelIoRace.cfg`](../../specs/tla/CancelIoRace.cfg) and
  [`CancelIoRaceLive.cfg`](../../specs/tla/CancelIoRaceLive.cfg)
  - Focused model for cancellation racing asynchronous I/O completion.
  - Covers cancel-before-completion, completion-before-cancel, failure-before-
    cancel, and stale completion after cancellation.

- [`specs/tla/WaitAnyLeftmost.tla`](../../specs/tla/WaitAnyLeftmost.tla) with
  [`WaitAnyLeftmost.cfg`](../../specs/tla/WaitAnyLeftmost.cfg),
  [`WaitAnyLeftmostLive.cfg`](../../specs/tla/WaitAnyLeftmostLive.cfg), and
  [`WaitAnyLeftmostRightNotifier.scenario`](../../specs/tla/WaitAnyLeftmostRightNotifier.scenario)
  - Focused model for deterministic `wait_any` selection.
  - Covers the rule that delivery chooses the leftmost ready child from the
    caller's requested child list, not whichever notifier happened to run first.

- [`specs/tla/NumericWidthSemantics.tla`](../../specs/tla/NumericWidthSemantics.tla)
  with [`NumericWidthSemantics.cfg`](../../specs/tla/NumericWidthSemantics.cfg)
  - Focused semantic model for width-specific numeric modules.
  - Covers bounded Int32/Word32 conversion decisions, add variant invariants,
    wrapping/saturating boundary values, and symbolic Float32 rounding
    invariants.
  - Does not execute Rust's `checked_*`, `wrapping_*`, `saturating_*`, or
    IEEE 754 operations; Rust unit tests cover those against the real code.

- [`specs/tla/broken/WaitAnyNotifierBroken.tla`](../../specs/tla/broken/WaitAnyNotifierBroken.tla)
  with [`WaitAnyNotifierBroken.cfg`](../../specs/tla/broken/WaitAnyNotifierBroken.cfg)
  - Intentionally broken negative-check model for the `wait_any` notifier
    policy.
  - Useful as a sanity check that the focused `wait_any` property can catch the
    wrong implementation shape.

- [`specs/tla/broken/ThreadedSchedulerNoRecheck.cfg`](../../specs/tla/broken/ThreadedSchedulerNoRecheck.cfg)
  and [`ThreadedSchedulerNoReap.cfg`](../../specs/tla/broken/ThreadedSchedulerNoReap.cfg)
  - Run `ThreadedSchedulerImpl.tla` with the recheck after parking turned off,
    or with scope exit not reaping children's tombstones, and without I/O
    (neither bug involves it). Both must fail, and do: without the recheck,
    after 4,159 states a parent stays parked on a child that is gone
    (`NoLostWakeup`); without reaping, after 1,950 states
    a child's tombstone outlives its terminated parent
    (`BoundedTombstones`).

Scenario files:

- [`specs/tla/CancelIoRaceStaleCompletion.scenario`](../../specs/tla/CancelIoRaceStaleCompletion.scenario)
- [`specs/tla/WaitAnyLeftmostRightNotifier.scenario`](../../specs/tla/WaitAnyLeftmostRightNotifier.scenario)

These are focused traces/examples for specific interleavings.

### Running the checks

- TLA+: `hiko run scripts/check_tla.hml` runs every maintained model and the
  negative checks in about two minutes, with `ThreadedSchedulerImpl` limited
  to 5,000 states. Each check must finish within the policy's
  `exec_timeout_ms` (60 seconds). The full threaded scheduler check takes
  about 6 minutes:

  ```sh
  tla specs/tla/ThreadedSchedulerImpl.tla \
    --config specs/tla/ThreadedSchedulerImpl.cfg -c MaxProcesses=2 \
    --allow-deadlock --max-states 20000000 --max-depth 1000
  ```

- Loom: `RUSTFLAGS="--cfg loom" cargo test -p hiko-vm --release loom` (a few
  seconds).

CI does not run these TLA+ and Loom checks. Run them before merging
changes to `threaded.rs`, `threaded/`, `scheduler.rs` or `sync.rs`.

## Loom

[`crates/hiko-vm/src/threaded/loom_tests.rs`](../../crates/hiko-vm/src/threaded/loom_tests.rs)
runs the threaded runtime's real lifecycle functions on two or three Loom
threads, each owning the process it acts on, and checks the process table
after every interleaving:

- await vs child completion (raw and result await);
- `wait_any` with two children completing at once;
- cancel vs completion;
- cancel vs I/O completion;
- tombstone removal (the parent is cancelled) vs the awaited child finishing.

The runtime takes its maps, sets, locks and atomics from
[`sync.rs`](../../crates/hiko-vm/src/sync.rs). Normal builds re-export the
`std` and `dashmap` types; `--cfg loom` builds use Loom's primitives, with a
map on one Loom `RwLock` in place of `DashMap`.

The tests catch real bugs. Each of these, reintroduced on purpose, makes a
test fail with the waiter left blocked: removing the recheck after parking in
`block_on_child`, removing it in `handle_wait_any`, and marking a child not
live before its tombstone is written.

Limits: each model runs with a preemption bound of 3; the worker loop, the
monitor loop and `run_to_completion` (which use OS threads) are not under
Loom; the `RwLock` map serializes operations that `DashMap` runs in parallel
on different shards.

### Quint

Quint files live under [`specs/quint`](../../specs/quint):

- [`specs/quint/README.md`](../../specs/quint/README.md)
- [`specs/quint/ProcessLifecycle.qnt`](../../specs/quint/ProcessLifecycle.qnt)
- [`specs/quint/ThreadedSchedulerImpl.qnt`](../../specs/quint/ThreadedSchedulerImpl.qnt)

Current status:

- `ThreadedSchedulerImpl.qnt` is a port of the earlier, slice-atomic
  scheduler model. It does not follow the step-by-step
  [`ThreadedSchedulerImpl.tla`](../../specs/tla/ThreadedSchedulerImpl.tla);
  prefer the TLA+ model.
- `ProcessLifecycle.qnt` is a lagging port of an older lifecycle model. Prefer
  [`specs/tla/ProcessLifecycle.tla`](../../specs/tla/ProcessLifecycle.tla) for
  current cancellation, `wait_any`, and `await_result` semantics.

If Rust source, maintained docs, TLA+, and Quint disagree, prefer them in this
order:

1. Rust source and tests,
2. maintained docs in `docs/`,
3. TLA+ specs in `specs/tla`,
4. Quint ports in `specs/quint`.

Reading order for runtime semantics: `ProcessLifecycle.tla` for meaning, then
`ThreadedSchedulerImpl.tla` for worker/scheduler structure, then
[`runtime.rs`](../../crates/hiko-vm/src/runtime.rs) and
[`threaded.rs`](../../crates/hiko-vm/src/threaded.rs) with its
[`threaded/`](../../crates/hiko-vm/src/threaded/) modules for what the models
do not cover yet.

## Fuzzing

Two `cargo-fuzz` crates cover the inputs a sandboxed caller controls. Each
target's property is "no panic"; the ones below add stronger checks.

| Target | Input | Property |
|---|---|---|
| `hiko-syntax/fuzz` `fuzz_lexer`, `fuzz_parser` | source | no panic |
| `hiko-syntax/fuzz` `fuzz_roundtrip` | source | pretty-printed output parses and is stable |
| `hiko-vm/fuzz` `fuzz_typecheck` | source | the type check ends, with an error or success, within `max_type_work` 200,000; a program that checks and has no imports compiles to bytecode the verifier accepts, and runs without a panic |
| `hiko-vm/fuzz` `fuzz_verify` | an encoded `CompiledProgram`, seeded from the repository's compiled programs | a program the verifier accepts runs (work 20,000, heap 20,000) to success or a `RuntimeError` |
| `hiko-vm/fuzz` `fuzz_verify_structured` | random instruction lists | same as `fuzz_verify` |
| `hiko-vm/fuzz` `fuzz_run_config` | TOML | an accepted run config generates `build-vm` source that parses as Rust and keeps the entry path and host-resource kinds as string literals |
| `hiko-vm/fuzz` `fuzz_exec_argv` | an `exec` argv rule and arguments | a match means the arguments start with the rule's fixed arguments (exactly them when `rest` is `none`); the rule's own arguments match; changing a fixed argument, or adding one to an exact rule, does not match |

The VM targets register only builtins with no host access (convert, string,
regex, json, math, bytes, hash, and `print`/`println` into a sink that drops
the text).

Running them (nightly toolchain, `cargo install cargo-fuzz`):

```sh
cd crates/hiko-vm/fuzz
cargo run --release --bin seed_corpus   # corpora from tests/, examples/, benchmarks/, libraries/, policies/
cargo +nightly fuzz run fuzz_verify -- -max_total_time=1800
```

A crash found by a target gets a fix and a regression test in the normal test
suite, not only an entry in the fuzz corpus.

### Results (2026-11-02, Apple M1 Max)

Each target ran 30 minutes with `-max_total_time=1800`, seeded with
`seed_corpus` (133 sources, 123 compiled programs, 11 configs):

| Target | Inputs run | Result |
|---|---|---|
| `fuzz_typecheck` | 1.7 million | clean |
| `fuzz_run_config` | 12.8 million | clean |
| `fuzz_verify_structured` | 7.0 million | clean after fix 1 |
| `fuzz_verify` | 6.3 million | clean after fixes 1 and 2 |
| `fuzz_exec_argv` | 1.4 million (60 s, AE) | clean |

Bugs found, each fixed with a regression test (#143):

1. **The VM panicked on a verified program.** The verifier checked only that
   a local slot was below `n_locals`, not that it was on the stack, so
   `Unit; SetLocal0` verified and dispatch indexed past the end of the stack.
   The verifier now requires the stack depth to cover the slot, and dispatch
   pops before indexing.
2. **The verifier panicked on hostile bytecode.** Handler clause targets were
   not checked against instruction boundaries; one inside an instruction made
   the stack-depth pass panic. They are checked now, and the lookup that
   panicked returns an error.

## What is covered today

Current coverage is strongest around:

- bytecode structural validity before VM execution,
- stack-depth underflow/overflow for verified bytecode paths,
- process lifecycle semantics,
- cancellation and async I/O interaction,
- deterministic `wait_any` selection,
- the threaded runtime's wake, cancel and tombstone protocol, modeled step by
  step and checked with Loom on the real code, and
- numeric width semantic boundaries.

Recent runtime hardening also added Rust tests and test-only invariants for
missing process entries and stale waiter registrations in the threaded runtime.
Those tests check the real implementation paths and complement the formal specs.

## What remains possible

Useful next verification work includes:

- add fuzz targets for lockfile parsing and filesystem capability path handling,
- run the fuzz targets in CI,
- refresh `ProcessLifecycle.qnt` to match the current TLA+ lifecycle model,
- check `ThreadedSchedulerImpl.tla` with 3 processes (needs a faster checker),
- bring the worker and monitor loops under Loom,
- model more of the threaded runtime as a refinement of the lifecycle spec,
- add model scenarios for cancellation racing child completion and parent-exit
  scope cleanup,
- document and model child resource/fuel budget inheritance policy, and
- add debug-only runtime invariants for GC references or process table
  transitions where they would catch bugs without affecting release behavior.

The goal is incremental coverage: each spec or verifier check should state a
small invariant clearly enough that both the model and the Rust tests can defend
it over time.
