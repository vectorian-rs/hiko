# Forward JSON reader: evaluation and timing gate

**Historical protocol.** At `9be468d`, the [runner](../../scripts/json-reader-evaluation.ts)
expects `text` rows. The [VM test](../../crates/hiko-vm/tests/json_reader_evaluation.rs)
emits `query` rows instead. It parses the input during setup, so this is not just
a name change. Expect 36 missing `text` rows per profile. Do not treat this run
as evidence for the original comparison below.

[#266 rev2](https://github.com/vectorian-rs/hiko/issues/266) completes selected
JSON source copying and freezes an **untimed** comparison. The
[reader contract](../rnd/json-reader.md) is implemented; this protocol is not permission
for timing, calibration, RSS profiling or a rollout claim. Parent #256 and #266
retain measurement/rollout acceptance after the implementation PR.

## Reproduction and frozen inputs

```sh
bun scripts/json-reader-evaluation.ts --out /tmp/hiko-json-evaluation/report.json
```

Use a fresh output path for every attempt. The harness refuses to overwrite a
report or freeze and writes source hashes, base/dirty diff identity, Cargo.lock,
toolchain, exact commands, fixture SHA256 and expected rows BEFORE probing.
It compiles reader+legacy-JSON-only and all-feature builds with Rust 1.99.1,
records rustc host/version and build flags, then hashes each actual test binary
before executing that exact binary. Build and probe logs are retained. The latter
is register-enabled, not a promise every call executes register bytecode; native
builtins still use the supported stack fallback. No timer/load probe is invoked.
Normal Cargo test duration messages are not sampled or used as performance data.

[Fixtures](../../tests/fixtures/json-reader/evaluation.json) contain 36 frozen
cases: n16/32/64 for one/few fields, repeated lookup, extract-once/reuse, wide
first/last/missing keys, arrays, nesting, long keys, Unicode and numbers.
The one-field and wide-first labels intentionally share a first-field control;
they are not independent data points or evidence for multiple speed wins.
[The VM test](../../crates/hiko-vm/tests/json_reader_evaluation.rs) validates the
fixture oracle independently. The protocol expects 108 text/ADT/reader rows per build.
The report includes missing/unrun/duplicate rows and full stdout/stderr; a partial
or failed matrix is unmet evidence, never a successful reduced subset.

All comparison fixtures have unique keys, literal paths without dots, and finite
representable numbers. Selected values are exactly integer 42 or explicitly
missing. This common profile avoids comparing the reader's source-order duplicate
semantics/raw-number fidelity with legacy last-wins/narrowed ADT semantics.
Separate source-copy tests cover duplicates, huge numbers, escapes and exact text;
they are fidelity checks, not comparable timing rows.

## What is compared

- **Text:** existing `Json.get`, which validates/reparses input for each query.
- **ADT:** existing `Json.parse`, with explicit Hiko object-list lookup.
- **Reader:** `of_string`, forward selection, `read_json_text`, then `finish`.
  Missing returns an explicit empty result in the fixture, not a new API contract.
- **Few fields:** reader searches first/middle/last in one forward pass; the
  other paths use their existing lookup mechanisms.
- **Repeated lookup:** the reader explicitly creates and finishes a new cursor
  per query. It cannot rewind. Construction/revalidation is counted, not hidden.
- **Extract-once control:** every backend performs one lookup before the setup
  marker, then reuses its detached string n times. Do not infer that real callers
  must repeatedly parse when extraction once suffices.

Setup, access and final validation are separated by explicit Hiko globals. The
VM runs one-reduction slices until each marker. Counter deltas (fuel/host only)
identify access work; no wall-clock subtraction or setup-excluded speed claim.
Reader setup admits input/scratch but does not certify the whole JSON. Reader
finish/suffix validation belongs to the complete-program row. ADT setup parses
fully; text holds unparsed input until a query. These differences are visible.
The reader's whole-input proxy charge is prepaid at creation, so lower access
host charges do not mean lower native work or measured speed.

Every completed row validates the same expected answer and full input; reader
handles must all be closed. Compiler/loading/Rust fixture setup are outside VM
counters and explicitly unmeasured, not silently billed as language work.

## Work and storage columns

| Column | Meaning / limitation |
|---|---|
| setup/access/complete fuel and host | Cumulative counters; access-only deltas are additive work counters, not time. Fuel/host guards each remain1e9. |
| live_heap_estimate | Accounted live heap storage at marker, including uncollected garbage; not post-GC reachable-only retention. |
| lifetime_peak_estimate | VM lifetime estimated peak at marker; not a phase-local or actual native allocation peak. Never subtract or sum peaks. |
| native_resources | Live native reader count; complete rows require zero. |
| native_storage_control | Separate standalone reader over the same input: visible retained buffer capacities, payload estimate and helper count after full traversal. This overlaps the VM payload ledger and must NOT be added to it. |
| unmeasured | Actual native transient allocation peaks, allocator metadata/rounding, RSS, compiler/setup outside VM and phase-local heap peaks. |

Input1MiB/depth128 and default VM heap/GC policy stay unchanged. The marker-step
bound is a harness refusal bound, not a raised VM quota. No allocator override,
second ledger, hidden cache or tariff tuning is introduced. The raw-copy tests
also check exact/one-short output admission, source-Arc release, GC roots and
shared sibling headroom; those controls are separate from comparative rows.

## Frozen timing protocol v1 — NOT authorized

These sampling rules are a proposal for a future separately approved run. This
file's hash freezes the protocol template, not a completed experiment. Before
any run, an authorization record MUST fill and freeze all of:

1. Exact base (starting candidate0196416667019e566016acd708ab7a2329c213aa)
   and final candidate full SHAs, fixture/source/build hashes, compiler/flags,
   feature/runtime modes and unchanged guards/expected results. No moving HEAD.
2. Named machine/OS/CPU/memory, AC state, idle admission and maximum wall-clock
   budget. Recommend15 consecutive one-second load samples below4, on AC;
   refuse on any violation rather than retry until favorable conditions.
3. Two warmup executions per cell, then nine interleaved paired repetitions,
   alternating AB/BA order. Preserve every attempt, failure/refusal and raw sample.
4. Setup/build, access-only and whole-program phases measured directly with
   explicit validation; no inferred subtraction of noisy wall times. Include
   parse/copy/final-validation and fixture preparation costs in their named rows.
5. Report medians, pair ratios and all samples. Proposed non-regression threshold:
   candidate/base median ratio at most1.10 for each unchanged baseline cell;
   any refusal, wrong answer or failed cell blocks an overall PASS. No favorable
   cell selection or universal improvement claim from a mixed result.
6. The new copy primitive does not exist on base: mark that API cell unavailable,
   not zero cost. Compare unchanged text/ADT/shared-reader controls across commits;
   candidate-only text/ADT/copy-reader comparisons are separate measurements.
7. Stop on load/power/limit/deadline violation, any wrong result or exhausting the
   authorized budget. Keep partial/failed rows; no automatic calibration/retry.

The host identity, final candidate, exact cells and bounded authorization are
not yet supplied. No timing acceptance exists. Lower proxy charges, untimed
counter growth, green CI, SELF review or a merge cannot fill this gate. Real
measurements may support a no-go/mixed rollout decision, not a forced win.
