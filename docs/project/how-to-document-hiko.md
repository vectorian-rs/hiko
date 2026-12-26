# How to Document Hiko

Give the reader one answer and enough evidence to act on it.

Build a path from the reader’s goal to a task, then to the rule or example that answers it.
Keep the answer in one place, even when several paths lead there. A reader should be able
to stop at each level without following a link back to understand the page.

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

Use the whitepaper to explain why Hiko exists and why a design was chosen.
Use the [language definition](../language/definition.md) to say which programs
are valid, how they are typed and what happens when they run.

## Recommended specification structure

Keep the definition as the entry point. Introduce programs and notation first.
For the core and modules, give syntax, static rules and evaluation rules in that
order. Cover processes and runtime behavior separately. Put derived forms,
the grammar, initial basis and builtin surface in appendices. Distinguish
implemented features from planned and omitted features.

If a section needs its own file, create it under `docs/language/`.
Update the indexes in the same change. Never direct readers to a planned file.

## Hiko-specific additions

Separate local evaluation from runtime transitions. For example, evaluating
`await` requests a join. Only the runtime can determine whether the child has
finished or the parent must wait. Specify both outcomes.

Define process creation, joins, `wait_any`, cancellation, capability checks
and value transfer. Model asynchronous work as labeled transitions over
processes, waiters, tombstones and I/O registrations. Distinguish requests
such as `Cancel` from outcomes such as `Cancelled`.

## Suggested formal judgments

| Question | Suggested notation |
| --- | --- |
| What type does an expression have? | `Gamma ⊢ e : tau` |
| Which bindings does a pattern introduce? | `Gamma ⊢ pat : tau => Gamma'` |
| Which interface does a specification describe? | `B ⊢ spec => I` |
| Which value does local evaluation produce? | `E ⊢ e ⇓ v` |
| How does a runtime step change shared state? | `P, R, W -> P', R', W'` |
