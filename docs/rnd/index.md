# Hiko research and implementations

What did we learn, what reached `main`, and what would justify another experiment?
Use the [roadmap](https://github.com/vectorian-rs/hiko/issues/213) for scheduling and
[topic docs](../index.md#documentation-map) for current behavior.

- **Implemented** means the named change merged. It does not mean released, or that every idea in the linked study shipped.
- **R&D** means a question, experiment or proposal. A closed issue, runnable example or merged design is not an implementation. A negative result is worth keeping.

[0.8](#08) · [0.9 research](#09-research) · [1.0 research](#10-research) · [Earlier studies](#earlier-studies)

## 0.8

### Implemented

| Subject | What reached main | Evidence |
|---|---|---|
| Language | [Canonical type syntax](../language/definition.md#type-syntax), closed records and [phase 1 integer ranges](../language/definition.md#integer-subranges-315-phase-1) | [#308](https://github.com/vectorian-rs/hiko/pull/308), [#290](https://github.com/vectorian-rs/hiko/pull/290), [#323](https://github.com/vectorian-rs/hiko/pull/323) |
| Libraries | [Structured outcomes](../language/error-handling.md) across Std, HTTP and providers; descriptive public type names | [#282](https://github.com/vectorian-rs/hiko/pull/282), [#304](https://github.com/vectorian-rs/hiko/pull/304), [#375](https://github.com/vectorian-rs/hiko/pull/375), [#394](https://github.com/vectorian-rs/hiko/pull/394) |
| Collections | Persistent [Dict](../../libraries/Std-v0.1.0/modules/Dict.hml) and [Set](../../libraries/Std-v0.1.0/modules/Set.hml) with String keys | [#367](https://github.com/vectorian-rs/hiko/pull/367), [#375](https://github.com/vectorian-rs/hiko/pull/375) |
| Runtime integrity | [Threaded runtime](../architecture/runtime.md) organization and restrictions on internal builtin imports | [#303](https://github.com/vectorian-rs/hiko/pull/303), [#328](https://github.com/vectorian-rs/hiko/pull/328) |
| Decoding and admission | [Shared bytecode decoder](shared-bytecode-decoder.md), stack-safe decoding and [native extension admission](../architecture/extensions.md#native-host-authority) | [#307](https://github.com/vectorian-rs/hiko/pull/307), [#330](https://github.com/vectorian-rs/hiko/pull/330), [#334](https://github.com/vectorian-rs/hiko/pull/334) |
| Data | [Forward JSON reader](json-reader.md), with a separate [build feature and grant](../builtins/builtin-audit.md), not random-access documents | [#269](https://github.com/vectorian-rs/hiko/pull/269) |
| Benchmark reporting | [Hiko replay of one scalar pair](../../benchmarks/report/README.md) to JSON, Markdown or SVG, not campaign qualification | [#408](https://github.com/vectorian-rs/hiko/pull/408) |

The [0.8 audit](2026-12-release-audit.md) records an earlier revision. Fixes merged for the
[quota test](https://github.com/vectorian-rs/hiko/pull/393), [diagnostic location](https://github.com/vectorian-rs/hiko/pull/396),
[type names](https://github.com/vectorian-rs/hiko/pull/394) and [partial builds](https://github.com/vectorian-rs/hiko/pull/400).
That is not release sign-off. [#272](https://github.com/vectorian-rs/hiko/issues/272) tracks the
aggregate check against the [original library inventory](library-outcomes/index.md).

### R&D during 0.8

These were investigated during the cycle. Listing them here neither adds nor removes release requirements.

| Question | Evidence and remaining work |
|---|---|
| How can scripts handle temporary HTTP failures? | [Checked statuses and bounded GET retries](http-status-retry.md): review the proposed retry conditions and limits before implementation. |
| Can agents measure an optimization reliably? | [#397](https://github.com/vectorian-rs/hiko/issues/397): [runner](https://github.com/vectorian-rs/hiko/issues/402) in verification; proposed [supervisor](https://github.com/vectorian-rs/hiko/issues/404), [collection workloads](https://github.com/vectorian-rs/hiko/issues/405) and [independent qualification](https://github.com/vectorian-rs/hiko/issues/407). Keep the [exact-commit VM gate](../architecture/performance.md#exact-commit-vm-gate) separate. |
| Which collection keys should Hiko support? | [Int key design](collection-key-design.md) only. [#416](https://github.com/vectorian-rs/hiko/pull/416) did not change Dict or Set. Measure String clients before changing either. |
| What can a Hiko script safely do for an agent? | [Scripting](agent-scripting.md), [Code Mode study](2026-12-code-mode.md), [decision task](code-mode-benchmark.md), [structured arguments](code-mode-strings.md) and [binary reads](code-mode-bytes.md). Fixtures are not model results. |
| Do checked identifiers compose? | [Validated ID examples](https://github.com/vectorian-rs/hiko/pull/384) demonstrate the pattern, not the [provider pilot](https://github.com/vectorian-rs/hiko/issues/273). |
| Can we shorten reviewer instructions without missing defects? | [Selective reading, #332](1.0-research.md#selective-audit-reading) and [blinded comparison, #333](1.0-research.md#review-quality). Designs only; retain both for 1.0. |
| What did we stop or combine? | [Parquet admission](1.0-research.md#parquet-admission) failed the prerequisite. [CLI launch](1.0-research.md#cli-launch) was inconclusive. [Compiler metadata](1.0-research.md#compiler-metadata) overlaps existing work. |

## 0.9 research

- [Predictable imports](import-scopes.md): [#382](https://github.com/vectorian-rs/hiko/issues/382) asks whether sibling imports need explicit scopes. See [current imports](../language/imports.md) before writing code.
- [Supply chain security](https://github.com/vectorian-rs/hiko/issues/359): investigate release identity, provenance, blocklists and audit. No new trust guarantee.

## 1.0 research

These are candidates to revisit, not a feature promise. The [research notes](1.0-research.md)
retain the five deferred investigations from 0.8, including the reasons to stop.

| Subject | Question to resolve before implementation |
|---|---|
| Agent reviews | [Measure detection and false alarms](1.0-research.md#review-quality) before deciding whether to [load fewer prompts](1.0-research.md#selective-audit-reading). |
| Data and tools | Can [SQLite snapshots](https://github.com/vectorian-rs/hiko/issues/411) be confined and bounded? This does not block the benchmark supervisor. Can [Parquet metadata](1.0-research.md#parquet-admission) be charged before allocation? |
| Compiler and tooling | Which [source boundaries](rust-source-layout.md) aid maintenance? Recheck [metadata overlap](1.0-research.md#compiler-metadata), [import spans](https://github.com/vectorian-rs/hiko/issues/276) and any [CLI launch recurrence](1.0-research.md#cli-launch) separately. |
| Performance | With verified measurements, revisit [growth](https://github.com/vectorian-rs/hiko/issues/205), [UTF-8 scans](https://github.com/vectorian-rs/hiko/issues/257), [interface copies](https://github.com/vectorian-rs/hiko/issues/275), [inlining](https://github.com/vectorian-rs/hiko/issues/207), [register coverage](https://github.com/vectorian-rs/hiko/issues/155) and [scheduler groups](thread-per-core.md). |
| Language and verification | Do fixed-size collections or [more precise inference](integer-ranges.md) justify new rules? What can a [CakeML-inspired proof experiment](../verification/cakeml-strategy.md) actually establish about Hiko? |

## Earlier studies

These are sources, not a work queue. Read measurements at their recorded revisions.

- **Language:** [type syntax](type-syntax.md), [Natural and Positive](natural-positive.md), [inference chains](2026-11-type-inference-chains.md) and [IPv4 representations](ipv4-representations.md). [Effect design](effects-design.md) and [typing](effect-typing.md) predate [removal of local effects](../language/effects.md).
- **Libraries:** [native extension design](native-extension-contracts.md), [infrastructure as code](iac-demo.md), [indexed JSON proposal](json-document.md), [parser comparison](json-document-comparison.md) and [reader evaluation](json-reader-evaluation.md).
- **Growth:** [audit](growth-audit.md), [Fiber joins](fiber-join-growth.md) and [curried calls](2026-12-curried-calls.md).
- **VM:** [June investigation](2026-06-vm-performance-investigation.md), [November review](2026-11-vm-performance-review.md), [interpreter survey](2026-11-interpreter-research.md), [Perceus reuse](2026-11-perceus-reuse.md), [register plan](2026-11-register-vm-plan.md) and [design](2026-11-register-vm-design.md).

## Updating this register

File a question under the cycle where it arose. Link its evidence and say what remains
unknown. For deferred work, link to the same notes from the later horizon with a reason
to revisit. On merge, list only the delivered part under **Implemented** with its PR
and current contract. Keep open questions under **R&D** and preserve dated results.
The [issue](../project/delivery.md#invariants) still owns approval, assignments and verification.
