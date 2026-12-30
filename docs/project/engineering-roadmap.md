# Hiko engineering roadmap

Hiko is a typed scripting language with host-controlled authority. The question
for each investment is what a user can do or verify that they cannot do today.
The [0.8 release plan](release-0.8/index.md) targets documentation of this roadmap,
not implementation of every proposal. [#213](https://github.com/vectorian-rs/hiko/issues/213)
tracks scheduling; [research](../rnd/index.md) records investigations, including negative results.

## What guides the work

- **Design coherent semantics.** Make absence, recoverable errors and terminal stops distinguishable.
- **Keep the architecture small and understandable.** Prefer an ordinary library or example to a new language rule.
- **Establish trustworthy execution boundaries.** Demonstrate both authorized operations and refusals.
- **Demonstrate behavioral correctness.** Check actual outcomes against an independent expectation.
- **Produce reproducible performance results.** Publish inputs, environment, raw observations and invalid runs.
- **Measure whether agents actually work better.** Count incorrect and harmful outcomes as well as successes.

## Ten initiatives

Baseline: 9be468d. The last column describes proposed work and its success criterion.
PR links identify evidence or prior research, not blanket implementation claims.

| # | Subject and goal | Current evidence | Proposed next test |
| --- | --- | --- | --- |
| 1 | Agent skill: teach agents to write Hiko | [Paired tasks](https://github.com/vectorian-rs/hiko/pull/378) and [argument fixtures](https://github.com/vectorian-rs/hiko/pull/399) have handwritten controls, not model results. | Compare a versioned short guide with no guide on held-out tasks. Report correct pairs, harm, repairs, latency, context and cost by model. |
| 2 | Property tests: minimize failures | Rust properties cover [syntax](../../crates/hiko-syntax/tests/proptest_roundtrip.rs) and [VM agreement](../../crates/hiko-vm/src/vm/register_check.rs). | Seed a collection defect, shrink the failing operation sequence and reproduce it before considering a Hiko API. |
| 3 | Simulation: exercise services offline | [Structured provider outcomes](https://github.com/vectorian-rs/hiko/pull/375) and [controlled deadline tests](https://github.com/vectorian-rs/hiko/pull/398) exist. | Reproduce success, malformed responses, partial failure and cancellation; separately demonstrate real admission denial. |
| 4 | Incremental checking: shorten edit feedback | [Offline compilation](https://github.com/vectorian-rs/hiko/pull/229) and [module storage](https://github.com/vectorian-rs/hiko/pull/357) do not establish incremental inference. | Benchmark cold, unchanged, body and signature edits. Compare diagnostics with clean checks after dependency, feature and policy changes. |
| 5 | Introspection: discover APIs without guessing | [Extension listing](../../crates/hiko-cli/src/modules.rs) and [compiler inventory](https://github.com/vectorian-rs/hiko/pull/425) serve different purposes. | Prototype machine-readable signatures and diagnostics. Check them against actual imports without confusing availability with permission. |
| 6 | Verification: explore bounded states | [Scheduler checks](https://github.com/vectorian-rs/hiko/pull/103) and [dictionary verification](https://github.com/vectorian-rs/hiko/pull/370) cover selected properties. | Explore cancellation versus completion. Publish bounds, a failing control and the gap between model and implementation. |
| 7 | Benchmarks: explain performance changes | [Hiko reports](https://github.com/vectorian-rs/hiko/pull/408) merged; [runner](https://github.com/vectorian-rs/hiko/pull/409) was draft at baseline. | Follow [#397](https://github.com/vectorian-rs/hiko/issues/397): qualify noise, retain failed attempts and independently replay results before optimizing. |
| 8 | Interactive execution: reuse bounded state | [Code Mode research](https://github.com/vectorian-rs/hiko/pull/401) investigates a single invocation, not persistent sessions. | Test expiry, isolation, cumulative quotas and reset; reject authority growth and compare with standalone execution. |
| 9 | Progressive self-hosting: use Hiko for engineering | [Benchmark replay](../../benchmarks/report/README.md) already uses Hiko. | Reproduce one more engineering report from frozen inputs without requiring the supervisor. Keep [SQLite research](https://github.com/vectorian-rs/hiko/issues/411) independent. |
| 10 | Developer experience: prove the first run | [Examples](../../examples/README.md) and a [historical audit](https://github.com/vectorian-rs/hiko/pull/389) provide a starting point. | Have a fresh reader reproduce a result, a type error and a policy refusal using only documented instructions. |

## Language and library design

[Domain types, evaluation and cost](domain-and-evaluation.md) connects the
introspection, verification and developer experience initiatives. It separates
existing guarantees from proposed syntax, library changes and research tests.

## Sequencing

Start with the first run and offline examples. Use them to design agent guidance
and behavioral checks, keeping evaluation cases separate from teaching examples.
Measure edit latency before changing caches. Establish a reproducible baseline
before optimizing the VM. Treat interactive sessions and further self-hosting
as experiments, not release dependencies. Performance benefits are **unmeasured**
unless a linked measurement establishes the specific comparison.
