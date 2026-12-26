# Simplify Hiko changes

If assigned one pass, run and report **only that pass**. Do not start the full
workflow, edit or delegate.

## Passes

Read the complete change, callers and tests. Coordinators arrange all four passes:

1. **Reuse:** compare ownership, errors and charging before sharing helpers,
   metadata or fixtures. Keep independent test oracles independent.
2. **Simplification:** prefer explicit matches and Rust types. Keep ordering
   visible, especially authorization before I/O.
3. **Efficiency:** check repeated decoding, clones, whole-input reads and retained
   resources. [Measure](../docs/measurements/call-paths.md) or label **unmeasured**.
4. **Abstraction:** fix duplication at its owner. Could a library wrapper replace
   a VM primitive? Keep host policy out of generic mechanisms.

## Consolidate and verify

Only the coordinator applies authorized edits.
Respect report-only requests. Similar waiter checks may need different cleanup
across cancellation. Never weaken a test or trade behavior for fewer lines.
For PRs follow the [review order](../docs/project/delivery.md#lenses), including
[all six audits](../docs/project/delivery.md#required-pr-audits).
