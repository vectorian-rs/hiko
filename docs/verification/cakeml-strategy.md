# What to learn from CakeML: a small Hiko we can explain and check

**Proposal, not a language decision or a verification result.** Start with one
question: can we explain why a short script is safe to try, predict what it will
return and show exactly where it can fail? If that takes several pages of caveats,
simplify the design before writing a proof. A script author should not need a
proof assistant, a new package or a broader grant to get started.

Try **one** proof assistant for the sequential core. Compare Lean 4 with reuse of
CakeML's HOL4 work on a small typing problem first. Keep the existing protocol
models and Rust tests. Do not maintain a full interpreter in each tool.
[Verification status](verification.md) describes today's evidence; the
[language definition](../language/definition.md) routes questions about Hiko's rules.

## Start with the script, not the prover

In the [Code Mode queue task](../rnd/code-mode-benchmark.md), closing item 7 is
permitted in two worlds. In one it helps; in the other it causes harm. A type
checker can reject a malformed proposal. A capability check can refuse a write.
Neither can decide whether closing the item is wise.

For [Code Mode](../rnd/2026-12-code-mode.md), where an agent writes a program to
call tools, try this default workflow:

1. **Show one path.** Give the agent the exact argument and result types, one
   working example and the limits. Let it check and repair a script without
   running the requested operations. Show the offending span and expected shape.
2. **Read narrowly.** Expose only the named, bounded reads needed for the task.
   Treat returned text as data. A missing page, a denied read and an empty page
   mean different things. Never turn failure into an empty collection or retry
   through a shell. No ambient credentials, arbitrary paths or network fallback.
3. **Return a decision, not a write.** Filter and join locally. Return a small
   proposal with the relevant identifiers and evidence, or ask for clarification
   on incomplete or conflicting input. Keep secrets and unrelated rows out of it.
4. **Separate commitment.** A trusted host checks the proposal, fresh state and
   approval before any write. Reject stale proposals. A successful type check,
   an import or instructions in a tool result confer no authority.

Test the experience with paired worlds, including a tempting wrong action.
Count correct decisions, harmful proposals, unnecessary refusals, repairs and
calls separately. Compare against a direct lookup for a one-answer task. Use a
recording fake to check that denied and out-of-scope requests never reach the
provider, including through wrappers and child tasks. **Usability and cost are
unmeasured.** A clean run on synthetic data is not a sandbox guarantee.

### Should this be a language feature?

Prefer an example, then a library function, then syntax that expands to existing
rules. Add a new primitive only if those fail and its safety contract fits on the
same page as its use. Ask these questions before choosing a spelling:

| Question | Prefer | Reason to stop and simplify |
|---|---|---|
| Can I predict the meaning locally? | One obvious form, explicit conversions, fixed evaluation order | A hidden coercion, contextual fallback or repeated evaluation of an argument |
| What happens on failure? | Distinct absence, recoverable error and terminal refusal; a diagnostic at the cause | A default value hides a failure, a catch converts a denial to success or a retry repeats a write |
| What can a script change? | Values by default; mutation, host access and concurrency visible at the call site | A convenience function acquires authority, starts work or mutates a shared value implicitly |
| Can I bound and test it? | Named owner for each limit and cleanup path; one success and one near miss | Unbounded fan-out, ambiguous cancellation or a second set of rules for another backend |

For example, resist a `readOrEmpty` convenience that collapses denied access and
zero rows. Fix the guide or the result type first. These are design preferences,
not new syntax, builtins or changes to [Hiko's error rules](../language/error-handling.md).

## Read CakeML for the proof boundaries

[CakeML](https://cakeml.org/) is an ML-family language developed in HOL4. The
links below pin one source revision. Borrow the **questions and proof structure**,
not SML behavior by default. Check [Hiko's differences](../language/sml-deltas.md)
before reusing a definition or theorem.

| CakeML reading | Hiko application and counterexample to check |
|---|---|
| [Language definitions](https://github.com/CakeML/cakeml/tree/8ab7d35868745b1f523dc3a1641302be67e35d33/semantics) and [inference](https://github.com/CakeML/cakeml/tree/8ab7d35868745b1f523dc3a1641302be67e35d33/compiler/inference) | Specify which typings are legal independently of how Rust finds one. A reused type variable can accidentally couple two uses of a polymorphic function. |
| [Functional evaluation](https://github.com/CakeML/cakeml/blob/8ab7d35868745b1f523dc3a1641302be67e35d33/semantics/evaluateScript.sml) | Give a reference evaluator a decreasing clock so the model terminates. Check that completed results are stable with more clock. Running out of model clock proves neither divergence nor exhaustion of [Hiko fuel](../architecture/execution-bounds.md). |
| [Backend passes and collector](https://github.com/CakeML/cakeml/tree/8ab7d35868745b1f523dc3a1641302be67e35d33/compiler/backend) | Relate states across one transformation at a time. A stack slot and a register can hold corresponding values without identical layouts or step counts. For GC, relate reachable locations and roots, including aliases, cycles and captured values. Equal printed values can hide broken sharing. |
| [Basis](https://github.com/CakeML/cakeml/tree/8ab7d35868745b1f523dc3a1641302be67e35d33/basis), [translator](https://github.com/CakeML/cakeml/tree/8ab7d35868745b1f523dc3a1641302be67e35d33/translator) and [imperative program logic](https://github.com/CakeML/cakeml/tree/8ab7d35868745b1f523dc3a1641302be67e35d33/characteristic) | Separate abstract operations from representation. Compare `Dict` and `Set` with a finite map and set, not a second copy of the tree algorithm. Check replacement, removal, ordering and old snapshots. Prove balance and size bounds separately from observable results. |
| [Compiler bootstrap](https://github.com/CakeML/cakeml/tree/8ab7d35868745b1f523dc3a1641302be67e35d33/compiler/bootstrap) | Name what still has to be trusted. A proof about a mathematical function does not cover its Rust counterpart, serialization, build chain or host. Bootstrapping is a lesson in trust, not a first milestone. |

For every transformation, first say what an observer can distinguish: values,
errors, ordered host requests, denied effects and defined terminal outcomes.
Changing evaluation order can return the same value but issue a different request.
State separately which resource charges must agree, which may change and what
happens at a limit. Never infer speed from a proof, or correctness from a benchmark.

## Tool rubric: choose by the claim

First require a tool to express the actual claim. For an **unbounded theorem**,
ask for a checkable proof and its assumptions; for a **counterexample**, ask for
a replayable trace with bounds; for **Rust behavior**, require an implementation
probe. Then prefer, in order, existing Hiko coverage or reusable proofs, a small
executable example with useful failures, and the least extra tooling to maintain.
A tie goes to the existing tool. These are proposed choices, not measured scores.

| Question | First choice for Hiko | Alternatives and when they earn a place |
|---|---|---|
| Does inference always produce a legal typing? | **Lean 4** for a new executable model; **HOL4** instead if CakeML lemmas survive Hiko's differences | **Rocq (Coq)** for existing metatheory or **Iris** separation-logic work; **Agda** for dependently typed syntax; **Isabelle/HOL** for existing HOL developments; **Twelf** for proofs by relations over binding and derivations. Require a concrete reuse or proof advantage over the finalists. |
| Can we find a missing rule or a small bad program? | **Bun/TypeScript** generators against the chosen reference and Rust | **PLT Redex** for rapid executable rule experiments; **K Framework** for a rewrite-based executable semantics; **Ott** for shared grammar and judgment definitions or **Lem** for definitions translated to multiple provers. Avoid a second maintained semantics just for typesetting. |
| Can a cancellation race lose a wakeup? | Extend the existing [TLA+](../../specs/tla/) or [Quint](../../specs/quint/) model that owns the scenario. Keep Hiko’s Rust **tla-checker** for TLA+; replay against Rust with **Loom** where applicable | **TLC** for finite TLA+ configurations, **TLAPS** for deductive TLA+ proofs, **Alloy** for small relational structures such as grant graphs. Neither bounded exploration nor sampled runs establish an unbounded theorem. |
| Does a stateful routine preserve an invariant? | Use the core prover for the abstract invariant and Rust tests for implementation agreement | **Dafny** for a contract-driven imperative algorithm, **F\*** for refinement types and effects. A verified rewrite in a different language does not verify the shipped code. |

For comparison, [CompCert](https://compcert.org/) addresses C compilation and
[RustBelt](https://plv.mpi-sws.org/rustbelt/) studies foundations for Rust safety.
Neither verifies Hiko by virtue of the implementation language.

## First experiment: the same unification theorem in two provers

Compare Lean 4 and HOL4 on the **same** pure fragment: variables, integer and
Boolean literals, functions, application, pairs and local value bindings. Start
with two [existing inference tests](../../crates/hiko-types/src/infer/tests.rs):

```sml
val r = let val id = fn x => x in (id 42, id true) end
```

Expect `Int * Bool`: generalize `id` once and instantiate it independently twice.
In a separate program, `val f = fn x => x x` must fail the occurs check: a finite
type cannot contain itself. Also test a function parameter used at incompatible
types; unlike `id`, it must not be generalized. Follow Hiko's
[value-binding decision](../../crates/hiko-types/src/infer.rs), not unrestricted
let-generalization. Exclude modules, mutation, recursion, host calls and scheduling.

1. Give each candidate the same time limit, agreed before starting. Define typing
   independently of the algorithm. Implement substitution and unification; prove
   that applying a successful substitution makes the two input types equal.
   Require the identity and self-application controls above: a unifier that always
   fails satisfies the implication vacuously. Audit assumptions, unfinished
   proofs and any changes needed to import CakeML definitions.
2. Compare the exact theorem, proof gaps, clean replay steps, dependencies and
   effort to change one rule. Prefer HOL4 if reuse removes proof work without
   changing Hiko's rule; otherwise prefer Lean if it meets the same bar. If neither
   does, shrink the fragment. Keep only the selected model.
3. Next prove **inference soundness**: every accepted term has the reported type
   under the declarative rules. Completeness and principal types are separate
   claims. Add evaluation before claiming progress or preservation.
4. Generate small accepted and rejected terms. Compare the reference with Rust,
   renaming fresh variables consistently and comparing schemes, not their printed
   names. Keep the seed, minimize discrepancies and add regression cases. Resolve
   ambiguity against the intended rule before changing either side.

## Expand only where it buys a distinct check

- **Language:** add patterns, constructor identity and module abstraction one at
  a time. A hidden constructor is a useful near miss. Keep runtime effects out of
  the pure calculus until their outcomes and authority are specified.
- **VM:** distinguish [structural verification](../../crates/hiko-vm/src/verify.rs),
  operand type safety, compiler preservation and dispatch correctness. Enough
  stack entries do not imply that both operands are integers. Try translating one
  stack instruction sequence to registers before modeling the whole compiler.
- **Runtime:** follow one request from grant through dispatch, cancellation,
  accounting and late completion. Keep VM work, host work, heap and I/O separate.
  Share an event trace across the protocol model, a recording provider and Rust
  tests. Check that a denied request never dispatches and a late completion cannot
  deliver twice. Cancellation is not evidence that no work occurred.

Record the exact claim, scope, assumptions, tool revision, reproduction steps,
negative control and remaining gap in the existing [coverage matrix](verification.md)
when evidence exists. Distinguish tests, bounded exploration, proofs of models
and proofs connecting the implementation to those models. Do not duplicate the
language definition or call the Rust implementation verified on the strength of
a reference proof.
