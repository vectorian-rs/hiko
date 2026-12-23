# How to Document Hiko

Give the reader one answer and enough evidence to act on it.

## Documentation rubric

Check the changed text in context. Record **PASS**, **FAIL**, **NOT CHECKED** or
**NOT APPLICABLE** for each row. Cite evidence or explain the gap. A failure
needs a location and the smallest correction. An unchecked item is not a pass.

| Check | Pass condition |
| --- | --- |
| Find the answer | A reader can choose one branch from the docs index and reach the owner through the topic index. The title and opening answer one question. |
| Connect ideas | Each heading develops its parent. Define terms before use. State the claim, show the evidence, then explain the consequence. Each paragraph answers a question raised by the preceding text. |
| Cut repetition | Each rule has one owner. Removing another sentence would lose a fact, reason, step, warning or necessary transition. Links say when the reader needs the target. |
| Write instructions | Use Simplified Technical English for procedures. Start with a verb. Give one action per sentence, at most 20 words. Put warnings before actions. State the expected result. |
| Preserve meaning | Use one term per concept. Keep identifiers, commands, numbers and units exact. Keep uncertainty and qualifications in research and risk analysis. Do not shorten them to meet a word limit. |
| Support the answer | Distinguish current behavior, intent, proposals and dated results. Cite source, tests or a [measurement report](../measurements/index.md). State what the evidence cannot show. |
| Check the route | Local paths and anchors resolve. Examples agree with the contract. Check the expected success or failure where safe. Report what you could not run. |

For example, “The VM is faster” gives no basis for a decision. A call-site listing
shows what the compiler emitted. It does not show elapsed time. To compare speed,
report timings for the same workload on both revisions.

## Design and specification

Hiko needs two complementary documentation tracks:

1. **Whitepaper**: design rationale, orientation, and motivation.
2. **Definition-style specification**: precise syntax, semantics, and runtime behavior.

Keep the whitepaper narrative-focused. Put formal phrase classes, judgment forms, semantic objects, and derived forms in a separate specification document.

## Recommended specification structure

Use [`../language/definition.md`](../language/definition.md) as the single entry point. Keep it short and accurate first.

Do not point agents at split files until those files actually exist. If the specification grows too large later, split it under `docs/language/` and update the indexes in the same change.

A useful initial outline is:

1. Introduction
2. Syntax of the Core
3. Syntax of Modules
4. Static Semantics of the Core
5. Static Semantics of Modules
6. Dynamic Semantics of the Core
7. Dynamic Semantics of Processes and Runtime
8. Programs
9. Appendices

Appendices should cover:

- derived forms
- full grammar
- initial basis and builtin surface
- current, intended, and omitted features

## Hiko-specific additions

Unlike the SML Definition, Hiko needs a formal VM/runtime seam. Document these runtime concepts explicitly:

- process lifecycle
- `spawn`, `await`, `wait_any`, and cancellation
- capability boundaries
- sendable-value transfer
- runtime states such as `Done`, `Yielded`, `Failed`, `Spawn`, `Await`, `AwaitResult`, `Cancel`, `WaitAny`, `Io`, and `Cancelled`

## Suggested formal judgments

A first specification can introduce judgments like:

```text
Gamma |- e : tau
Gamma |- pat : tau => Gamma'
B |- spec => I
E |- e ⇓ v
P, R, W -> P', R', W'
```

Use these to separate:

- core typing
- pattern typing
- module and signature elaboration
- local dynamic semantics
- runtime transitions over process tables, waiters, tombstones, and I/O registrations

Model asynchronous execution as a labeled transition system at the VM/runtime layer.
