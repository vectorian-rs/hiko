# Hiko architecture axis audit

Audit whether changing one part of Hiko changes another part's contract. Start
with the code and a concrete program, not a proposed refactor. Distinguish a
necessary interface (the compiler and VM must agree on bytecode) from a leak
(the compiler must know which cloud provider implements a host function).

**Target:** the requested subsystem, feature or revision; default to the whole
repository. Record the exact commit, build profile and exclusions. Report only
unless edits are explicitly authorized. Follow the [assigned role](index.md)
and [delivery gates](../project/delivery.md). An audit does not authorize fixes.

## Map the axes

Treat these as starting points and questions, not claims about the checkout.
For each axis, name its owner, the contract it exports and what can vary behind it.

| Axis | Start with | Boundary to test |
| --- | --- | --- |
| Language and static types | `hiko-syntax`, `hiko-types`, [language definition](../language/definition.md) | Can a scheduler, host policy or provider change the meaning of the same well-typed core program? Does a type check accidentally confer authority? |
| Bytecode and ABI | `hiko-compile`, `hiko-builtin-meta`, [VM verifier](../verification/verification.md#bytecode-verifier) | Who defines each opcode, constructor tag and builtin signature? Can a consumer disagree with the producer or execute malformed input? |
| Execution and processes | `VM`, `Runtime`, `ThreadedRuntime`, [runtime contracts](../architecture/runtime.md) | Which values, failures and lifecycle guarantees must survive a change of VM backend or scheduler? Which completion orders are permitted? |
| Authority and resources | `RunConfig`, `SharedBudget`, `Heap`, [execution bounds](../architecture/execution-bounds.md) | Does every route enforce the same grants and applicable limits? Who owns a debit or reservation after a spawn, partial transfer or cancellation? |
| Standard library, host and distribution | `libraries/`, `hiko-cli`, [extensions](../architecture/extensions.md) | Can the host omit a domain provider without changing core semantics? Separate static linkage, module visibility and permission to invoke an operation. Where does application policy enter? |

## Trace and challenge the boundaries

These are example probes, not a checklist. Skip probes unrelated to the target.
For a repository-wide audit, map all five axes and state which interactions you
sampled. Do not imply that a sample covers the full matrix.

1. **Trace real programs.** Follow a small typed program from `hiko check` and
   `hiko run` through inference, compilation, verification and execution. Record
   actual files and symbols, including where the paths diverge. Try an ill-typed
   variant and a malformed bytecode fixture. Check rejection stage and diagnostics
   against an independent expected result, not just agreement between backends.
2. **Trace an effectful operation.** Compare a direct file read with one in a
   spawned child. Follow authorization, dispatch, delivery and join. Contrast a
   missing file with a denied path and an exhausted byte budget. Check the
   [error contract](../language/error-handling.md), root failure and bytes charged,
   not just printed output. Does changing scheduler preserve the resource
   contract? Use the [resource audit](resource-audit.md) for cancellation,
   late completions and the accounting ledger.
3. **Check dependencies mechanically.** Compare `cargo tree --locked -p hiko-cli -e normal`
   with its `--all-features` output. Search core sources for provider names,
   feature gates, platform branches and direct host access. Classify each hit by
   owner and purpose. A search miss is not proof: build without the provider.
   Use the [authority audit](authority-audit.md) to test a linked provider
   without granting access to the protected resource.
4. **Test one change at a time.** Hold source, inputs, grants and limits fixed
   except for the axis under test. Compare supported stack/register VM builds,
   single-threaded/threaded schedulers, default/all features, CLI/embedding and
   target platforms as relevant. Include interactions such as a child losing a
   shared budget while I/O is pending. Assert allowed outcomes, not identical
   timing or thread order. Record untested combinations rather than extrapolating.

## Report and decision

Use the [audit report format](index.md#audit-reports). If asked to save a report,
use the requested path or place `YYYY-MM-DD-axis-audit.md` in the nearest
[topic folder](../index.md#maintenance-rule) and update its index.

- State the contract as implemented, separately from proposals and intended
  improvements. Include an ownership map and the necessary integration points.
- Give a compatibility matrix with one row per relevant combination. Track
  **implemented**, **built**, **tested** and **qualified** separately. Qualify
  only against a named contract with passing evidence. Mark unsupported, failed
  and unknown cases explicitly. Include commands, results and test counts.
- For each leak, give a reproducible scenario and a regression test. Do not
  equate VM quotas with hard CPU or RSS isolation.
- Conclude which boundaries hold, which leak and which remain unproven. A
  boundary holds when a supported substitution preserves the promised behavior
  without unrelated edits, and tests demonstrate it. Give an incremental repair
  order. If fixes are authorized, limit them to confirmed in-scope findings and
  rerun the affected combinations.

Method adapted from Keel (`artalis-io/keel`, `10fad338`, MIT), via the
Inkleberry Finn and Xlm Rose architecture audits.
