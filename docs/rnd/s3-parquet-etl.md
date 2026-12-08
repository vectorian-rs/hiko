# Native S3 Parquet ETL

**Proposal; not implemented.** The [older Parquet proposal](../builtins/parquet.md)
explores file inspection and bounded row materialization. This is the proposed
first `Parquet` module: native plans, not an inspection API alongside them.
File inspection can be revisited as helpers on the same Parquet types; the
older draft does not reserve a second module or commit us to association-list
rows. Today [`Aws.S3`](../../extensions/hiko-ext-aws/src/S3.hml) lists buckets,
not objects. No CLI subprocess or generic `ObjectStore` API.

## Goal

Rewrite a date partition from S3 to staged S3 Parquet: project a few columns,
filter `gender = 'male'`, and preserve the selected rows. Hiko chooses keys,
limits jobs, and decides what to publish. Rust does the range reads, columnar
decode, projection, filter, and write. The performance goal is to beat the
faster tuned Python + PyArrow or Polars baseline on the same workload and
under the same resource constraints. This is a hypothesis, not a speed claim.

## Boundary and proposed operations

- `S3.list_objects_page`: return bounded metadata plus an optional continuation
  token. The coordinator keeps one bounded page and does not accumulate results.
- A later `Aws.S3` adapter constructs a Parquet source from an authorized
  bucket/key pinned to a version ID or conditional ETag. The native reader
  refuses inconsistent versions, invalid ranges, or unexpected full bodies.
  A standalone S3 range-read API may be useful but isn't a prerequisite.
- A later `Aws.S3` adapter constructs a Parquet sink for an authorized staging
  key. Upload backpressure is mandatory. The scope completes on success and
  attempts abort on error or cancellation; cleanup failure is observable and
  never counts as success. An ambiguous completion may leave an object behind;
  resolve it before publication rather than assuming rollback.
- A bounded Fiber helper owns the active children, pulls another key when one
  finishes, and reports each outcome without keeping a result list. Reuse
  [`wait_any`](../architecture/runtime.md#structured-concurrency) and join;
  `Fiber.any` cancels the other children and is not this operation. Stop pulling
  on shutdown and cancel/reap outstanding children. A child resolves a
  policy-authorized native client context; it must not capture an arbitrary
  opaque handle or gain broader grants. Channels and `Event` are not required.

### Plan values and resource ownership

The proposed Hiko surface below is for a later slice, not an export of the
offline prototype:

```sml
type source
type sink
type plan
type sink_options
type summary
type error
type provider_error

datatype lit = Str of string
datatype pred = Eq of string * lit

(* The full error datatype is deferred; it includes Provider of provider_error. *)

val scan   : source -> plan
val select : string list -> plan -> plan
val where  : pred -> plan -> plan
val write  : plan -> sink -> (summary, error) Result.result
```

`Parquet` owns opaque `source` and `sink` types. A local-file adapter and,
later, an `Aws.S3` adapter construct them through a restricted native factory.
`Parquet` need not import or depend on `Aws.S3`; provider adapters depend on
the Parquet contract. Hiko callers still use S3 bucket/key operations by name.
Read/write adapters and protected resource registration are Rust details, not
a public object-store API. New predicate forms can extend the plan vocabulary
without changing `write` or adding execution verbs.

The plan builders perform no I/O. `scan` starts with all input columns.
Repeated `select` calls may reorder or narrow the current projection, but
cannot reintroduce a removed column. Each list must be nonempty and contain
unique names. Repeated `where` calls combine with AND. `write` validates every
step before streaming into the sink; a later step does not erase an invalid
earlier one. Predicates always refer to input columns, even when not projected.
`Eq (column, Str text)` compares the
UTF-8 bytes of `text` to a UTF-8 or binary column value, byte-for-byte, with
no normalization or collation. Null never matches. Dictionary encoding has
identical semantics: compare dictionary values, not their integer IDs. The
offline slice exercises flat UTF-8; binary support is a later surface contract.

Hiko has no region typing. A callback may retain a source, sink, or plan, but
the runtime invalidates the underlying resource on scope exit, including
failure or cancellation. A later `write` checks both handles and terminates
the current process on use after scope, before doing data I/O. A retained
plan cannot keep a source alive or reopen it. The owning native scope still
coordinates cleanup of any in-flight operation.

### Outcomes and output

Missing columns, invalid projections, incompatible schemas, malformed
metadata or data, and proven provider read/write failures are recoverable
data. `Parquet.error` includes `Provider of provider_error`: an opaque native
cause with provider identity and structured cause, supplied by the adapter,
not by matching SDK strings. The Parquet type does not import an Aws type;
provider-specific inspection is the adapter's responsibility. A changed S3
object version is a provider failure, not a closed handle. Authorization
denial, cancellation, deadlines, budget or quota refusal, expired scoped
handles and runtime invariant failures stay terminal. A valid page too big
to pre-admit is a **resource-limit refusal**, not a malformed-file error.
Integrate this classification with #272 before any Hiko API ships.

For one object, preserve input row order among matches. Project columns in
the requested order and preserve their types, nullability, and field IDs
where present. Fail rather than silently discard schema attributes required
by the contract. The caller supplies one Parquet-owned `sink_options` value
when opening either kind of sink: output codec, positive row-group row limit,
and key-value metadata policy. Parquet validates those settings for both
adapters. V1 requires the explicit drop policy; copied metadata can describe
a different schema. Byte limits may force earlier row-group
flushes, never over-budget allocations. There is no ordering guarantee across
parallel objects. Output-format controls are part of equivalence at the
performance gate.

Start with object-local rewrites and explicit staging. A caller may publish a
manifest after validation; deduplication, retry, and commit semantics are
separate. No global sort, join, grouping, row-list API, or arbitrary SQL.

## Data path and performance hypothesis

1. Read the fixed eight-byte trailer first. Validate its magic, checked footer
   range against the file length, and declared footer length against the
   metadata budget. Refuse an oversized declaration before requesting the
   footer body; do not rely on a speculative footer prefetch. Then parse the
   admitted footer. Its encoded length is not an allocation bound: prove
   that collection lengths, including row groups, columns and key-value
   metadata, are rejected or pre-admitted before parser allocations.
   Validate schema and projected columns before writing. Use modern
   `min_value`/`max_value` only when both are present
   and valid, not inverted, and the column declares the type-defined order.
   For equality, a literal strictly outside the inclusive bounds cannot
   match. Truncated minima/maxima may be valid lower/upper bounds without
   being exact values. Neither a false nor a missing exactness flag forbids
   this check. Never use legacy signed `min`/`max` ([PARQUET-686][legacy])
   or an undefined order. Preserve field provenance: a normalized pair alone
   isn't enough to tell modern bounds from a legacy fallback.
2. Compare projection with post-decode filtering against predicate-first
   filtering via Arrow's `with_row_filter` (`RowFilter`). Both use the same
   projection, predicate and safe group pruning. A no-match group should not
   need output-only ranges. With valid page indexes, use the offset index
   to locate output pages intersecting the actual row selection. V1 does not
   use page-level string min/max to infer the selection. Generate fixtures both with and without
   ColumnIndex/OffsetIndex. Absent or unusable indexes fall back to the
   conservative scan. Scattered matches can make wider reads cheaper than
   many small GETs; coalescing and read-ahead stay private to the engine.
3. Stream native batches into a staged writer. The VM passes only an object
   descriptor and plan and receives completion metadata. Range reads and
   batches must not invoke VM callbacks. Count metadata and data bytes fetched,
   range requests, row groups pruned, rows written, and transfer bytes at the
   VM seam separately. A source request counter is not observed S3 traffic.

**Primary fixture:** 3 prefixes × 32 objects × 128 MiB = 12 GiB of compressed
input (design workload, not a fixture already built). Compare clustered and
mixed `gender` values at the same 50% row match rate, holding schema, codec,
row-group configuration and manifest constant; record actual file sizes.
A 50% reduction in fetched bytes would give about 6 GiB before extra metadata
reads; a 50% row match alone does not imply that. Every mixed row group has
both values, so min/max cannot prune it; the remaining opportunities are
projection, late materialization and, if the selection permits, page skipping.
Generate small CI fixtures in tests, not committed binary files. The later
performance gate adds a larger skewed workload with recorded sizes.

## Resource model

Keep three independent limits: active object jobs, live S3 connections, and
admitted native bytes. Example targets are 8 jobs, 4 connections, and 256 MiB
accounted memory: 32 MiB input ranges, 128 MiB decoded batches and scratch,
64 MiB encoder and pending upload data, 32 MiB metadata and listing. These are
proposed budgets, not measured RSS. File count is not part of the bound:
retain a page, the bounded window, and incremental summaries, not a manifest
or result list proportional to the dataset. Multipart bookkeeping must also
be bounded. Account for VM/runtime, allocator, TLS and other overhead
separately. A row-count limit does not bound decoded bytes.

Reserve capacity before reading, decoding or buffering output, and retain the
charge until the allocation is no longer live. Keep downstream capacity
available so a producer cannot hold every buffer while waiting for a writer.
A decoder, metadata parser or writer whose allocations cannot be bounded is a
blocker for claiming this native memory contract. Refuse oversized units that
cannot be split safely; don't allocate first and check afterwards. Use actual
admission counters for invariants and measure RSS separately.

The S3 client must share one authorized transport across its participating
jobs. A hard four-socket cap counts idle sockets too: reserve before dialing,
keep the slot through close, count reconnects, and route listing, ranges and
uploads through that same cap. Test the actual connector, including slow body
reads and cancellation; an SDK idle-pool limit and a request semaphore are not
live socket caps. Credential endpoints have separate policy and are not part
of an S3-only cap. The existing AWS extension reuses SDK clients through a
handle, but that is not evidence it enforces this transport contract. No
shipping a weaker cap under the same name.

## Delivery sequence and stop conditions

1. **Offline admission feasibility first.** Use Arrow Rust Parquet 60.2.0
   [`AsyncFileReader` and `ParquetRecordBatchStreamBuilder`][arrow], with the
   repo's Tokio dependency and a local counting range adapter. Investigate
   what metadata can prove before allocation for compressed and uncompressed
   pages, dictionaries, variable-width values, conversion scratch, and writer
   state. Reader/writer APIs do not provide a custom allocator at this seam;
   do not infer a whole-process bound from adapter counters or header claims.
   Test an over-budget footer declaration (trailer read only, no footer range)
   and small footer bodies with oversized metadata collection counts. In the
   second case show refusal or reservation **before** allocating collection
   capacity; a range log or an error after parser allocation is not evidence.
   If Arrow's metadata parser cannot be bounded at this seam, record it as
   the A3 no-go and stop. Identify a counterexample or an admitted envelope
   before polishing the
   full-read/projection/predicate-first comparisons. Generate deterministic
   fixtures with the pinned Arrow writer during tests; where it cannot emit
   legacy or truncated statistics, construct the metadata case explicitly.
   Verify valid truncated bounds prune an out-of-range equality literal,
   and that equality at a bound or inside the interval is retained for
   evaluation, not pruned.
   A no-go is a result, not approval to continue to AWS integration. No VM or
   `Aws.S3` changes, live credentials, or timings in this slice.
2. **Native S3 integration only after separate approval.** Rebase on the
   structured AWS outcome work (#281); add explicit grants and a shared
   transport. A fake S3 service verifies block/refill, conditional reads, the
   socket cap, output backpressure, cancellation/cleanup, exact VM boundary
   shape, and budget enforcement, including the unseen allocation blockers
   from slice 1. No live credentials required for tests.
3. **Performance gate only after a measurement plan is approved.** Against
   independently tuned PyArrow and Polars, compare identical snapshots,
   selected rows/schema, explicit output encoding and durability boundary,
   memory and S3 socket envelopes, and report separate cold/warm runs. Include
   selective, full-scan and skewed cases. Record median and tail wall time,
   observed S3 bytes/requests, live sockets, peak RSS and any spill. Proposed
   win: at least 20% lower median than the faster baseline with no worse p95
   on the target workload. If we cannot enforce like-for-like limits, or the
   native path cannot remove a measured bottleneck, do not claim a win.

## Offline result: A3 no-go for the stock parser

The [test-only harness](../../crates/hiko-parquet/tests/admission.rs) used
Arrow Rust Parquet 60.2.0 and an in-memory range adapter. It admitted ranges
before copying and held the charge until the last `Bytes` slice was dropped.
A 65-byte footer inside the file was refused on a 64-byte metadata budget:
only the eight-byte trailer was fetched. The same range was read when the
budget was raised to 65 bytes; that control does not parse the footer.

For a 1,024-byte budget, these smaller footers passed range admission but
were all rejected by the parser. The table shows the largest **individual
allocation request** observed on the test thread before the error on the local
64-bit macOS debug build. It is not peak live memory or RSS.

| Declared collection (512 items) | Encoded footer | Largest request | Parser result |
|---|---:|---:|---|
| Row groups | 537 B | 49,152 B | Missing required columns |
| Schema elements | 519 B | 49,152 B | Missing required name |
| Key-value metadata | 539 B | 24,576 B | Missing required key |
| Row-group columns, schema has one | 539 B | 424 B | Count mismatch |

The [row-group decoder][thrift] and [shared Thrift vector decoder][vectors]
check that each declared element could occupy at least one remaining wire
byte. The unpadded tests fail that check before the large allocation. The
padded controls satisfy it; then the parser reserves `Vec<T>` capacity before
validating any elements. The range ledger still charges only the footer
bytes during that call. The column-count mismatch has its own early check and
does not show the same expansion in this fixture.

The source audit also identified downstream gaps, not additional measured
failures: [page decode][pages] reserves advertised uncompressed capacity
before decompression; [dictionary decode][dict] reserves offsets by value
count; [byte-array decode][strings] separately reserves offsets and grows the
values buffer. [ArrowWriter][writer] exposes memory and progress estimates
for in-progress columns, not a pre-allocation admission hook. A batch row
limit, compressed-range limit or writer estimate does not cover these paths.

**Stop before A1/A2.** The stock footer parser behind a range budget cannot
satisfy the approved A3 contract. This is not a no-go for Parquet itself, nor
for every restricted engine or separately approved bounded metadata design.
No scan comparisons, native S3 work, RSS measurements or throughput results
are claimed. A follow-up must establish a pre-admitted metadata parser before
using it in a runtime reader; range counters alone are not sufficient.

## References

- [OCaml Polars lazy frames][polars]: projection/filter plans over a native
  engine. Hiko's rewrite writes to a sink rather than returning a dataframe.
- [Eio flow][eio]: scoped I/O and consumer-driven reads.
- [Jane Street Async Pipe][async]: pushback is advisory there; Hiko needs
  enforced byte admission in the native S3/Parquet path.

[arrow]: https://docs.rs/parquet/60.2.0/parquet/arrow/async_reader/index.html
[legacy]: https://issues.apache.org/jira/browse/PARQUET-686
[polars]: https://github.com/mt-caret/polars-ocaml/blob/main/lib/lazy_frame.mli
[eio]: https://github.com/ocaml-multicore/eio/blob/main/lib_eio/flow.mli
[async]: https://github.com/janestreet/async_kernel/blob/master/src/pipe.mli
[thrift]: https://github.com/apache/arrow-rs/blob/60.2.0/parquet/src/file/metadata/thrift/mod.rs#L810-L831
[vectors]: https://github.com/apache/arrow-rs/blob/60.2.0/parquet/src/parquet_thrift.rs#L759-L775
[pages]: https://github.com/apache/arrow-rs/blob/60.2.0/parquet/src/file/serialized_reader.rs#L439-L461
[dict]: https://github.com/apache/arrow-rs/blob/60.2.0/parquet/src/file/metadata/dictionary.rs#L122-L141
[strings]: https://github.com/apache/arrow-rs/blob/60.2.0/parquet/src/arrow/array_reader/byte_array.rs#L361-L392
[writer]: https://github.com/apache/arrow-rs/blob/60.2.0/parquet/src/arrow/arrow_writer/mod.rs#L301-L326
