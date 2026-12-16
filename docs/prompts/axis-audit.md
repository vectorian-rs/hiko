# Hiko architecture axis audit

Start with source and a concrete program, not a proposed refactor. Which contracts
must hold when one component changes? Distinguish a required
interface (compiler and VM agree on bytecode) from a leak (the compiler must
know which provider implements a host function).

For [PR verification](../project/delivery.md#required-pr-audits), trace the diff
and affected contracts. For standalone work, use the requested target or, if
unspecified, the repository. Record revision, profile, scope and exclusions.

## Map the axes

Name each relevant owner, its contract and what may vary behind it. For a
repository audit map all five axes and identify the interactions sampled.

| Axis | Boundary to test |
| --- | --- |
| [Language](../language/definition.md): `hiko-syntax`, `hiko-types` | Can a scheduler, policy or provider change the meaning of the same well-typed core program? Can type checking confer authority? |
| [Bytecode and ABI](../verification/verification.md#bytecode-verifier): `hiko-compile`, `hiko-builtin-meta` | Who defines opcodes, constructor tags and builtin signatures? Can producer and consumer disagree? |
| [Execution](../architecture/runtime.md): `Runtime`, `ThreadedRuntime` | Which values, failures and lifecycle guarantees survive backend or scheduler changes? Which completion orders are permitted? |
| [Authority and resources](../architecture/execution-bounds.md): `RunConfig`, `SharedBudget`, `Heap` | Does every route enforce the same grants and applicable limits? Who owns a debit or reservation after spawn, partial transfer or cancellation? |
| [Libraries and host](../architecture/extensions.md): `libraries/`, `hiko-cli` | Where does application policy enter? Separate linkage, visibility and permission. Can a provider be omitted without changing core semantics? |

## Trace and challenge the boundaries

Choose relevant probes, not the whole matrix. Record files and symbols.

- Trace a small program through `hiko check` and `hiko run`, from inference
  through compilation, verification and execution. Record where the paths diverge.
  Compare rejection stages and diagnostics for ill-typed source and malformed
  bytecode against independent expectations.
- Compare direct and child reads: missing file, denied path and exhausted budget.
  Trace authorization, dispatch, delivery and join. Check [errors](../language/error-handling.md),
  root failure and [charges](resource-audit.md), including late completion.
- Compare `cargo tree --locked -p hiko-cli -e normal` with `--all-features`.
  Search core sources for provider references, feature gates, platform branches
  and direct host access. Classify each hit by owner and purpose. Build without the provider;
  [test refusal](authority-audit.md) with it linked.
- Vary one axis at a time: stack/register VM, scheduler, features, CLI/embedding
  or platform. Hold other inputs fixed. Test interactions such as shared budget
  exhaustion during pending child I/O. Assert permitted outcomes, not thread order.

## Report and decision

Use the [audit format](index.md#audit-reports). Separate current ownership and
contracts from proposals. Give a matrix with one row per relevant combination:
implemented, built, tested, qualified. Qualify only with passing evidence for a
named contract. Include commands and test counts. Mark unsupported, failed and
unknown cases. VM quotas do not prove CPU or RSS isolation.

Report what holds, leaks or remains unproven. Tests must show that a supported
substitution preserves the contract without unrelated edits. Give a reproducer,
regression test and repair order for leaks.
Only fix confirmed issues when authorized; rerun affected combinations.
If asked to save, use the requested path or `YYYY-MM-DD-axis-audit.md` in the
nearest [topic folder](../index.md#maintenance-rule) and update its index.

Method adapted from Keel (`artalis-io/keel`, `10fad338`, MIT), via the
Inkleberry Finn and Xlm Rose architecture audits.
