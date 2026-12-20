# Verification Documentation

Bytecode verifier status, formal model inventory, dated assessment snapshots, and verification reading order.

| File | Status | Summary |
|---|---|---|
| [`verification.md`](verification.md) | Current source of truth | Current bytecode verifier guarantees/non-guarantees, formal spec inventory, TLA+/Quint coverage, remaining risks, and roadmap. |
| [What to learn from CakeML](cakeml-strategy.md) | Proposal | Simple language design, safe agent scripting, tool selection and a first typing experiment. |
| [`verification-status-20260428.md`](verification-status-20260428.md) | Dated snapshot | Verification grade snapshot from 2026-04-28, rationale, short path to B+/A-, and reassessment prompt. |

## Recommended use

- Start with [`verification.md`](verification.md) for any verifier, fuzzing, scheduler-correctness, deadlock, wakeup, cancellation, or model-checking work.
- Treat dated snapshots as historical assessments; create a new snapshot instead of editing old dates.
