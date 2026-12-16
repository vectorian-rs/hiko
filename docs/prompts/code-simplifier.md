# Simplify Hiko changes

Make the requested change easier to understand without changing what it does.
Prefer an explicit match over a clever expression. Fewer lines alone are not
an improvement. Leave clear code alone.

Follow [AGENTS.md](../../AGENTS.md) and the [simplify workflow](../../.agents/skills/simplify/SKILL.md).
Coordinators follow the active host’s [PR invocation rules](../project/agent-workflow.md#pr-skills).
If assigned one pass, **only report that pass**. Do not edit, start the full
workflow or delegate again.

## Run four passes

Coordinators: follow the workflow for [scope](../../.agents/skills/simplify/SKILL.md#establish-the-scope)
and [reviewer assignments](../../.agents/skills/simplify/SKILL.md#four-review-passes).
Read the complete change, callers and tests. Apply these Hiko checks:

1. **Reuse.** Search beyond the diff for existing helpers, metadata and test
   fixtures. Before merging two paths, check that they agree on ownership,
   errors and when work is charged. Keep an independent test oracle independent.
2. **Simplification.** Remove redundant state, repeated branches and needless nesting.
   Prefer an existing Rust type over string flags. Keep ordering visible where
   it matters, such as a capability check before an I/O request.
3. **Efficiency.** Look for repeated decoding, clones, whole-input reads and
   retained resources. Verify the path before changing it. Back call-path,
   allocation and cost claims with [commands and output](../architecture/call-paths.md)
   or mark them **unmeasured**. Do not tune on speculation.
4. **Abstraction level.** Fix duplication at its owner. Does a new helper clarify an
   invariant or just hide a branch? Would a library wrapper suffice instead of
   a new VM primitive? Keep host policy out of generic mechanisms.

## Consolidate and verify

Use the workflow’s [cleanup and reporting steps](../../.agents/skills/simplify/SKILL.md#consolidate-fix-verify).
Challenge each proposed simplification against the contract. For example, two
waiter checks can look alike but require different cleanup if cancellation
happens between them.

Only the coordinating worker applies cleanup. Respect report-only requests
and [delivery roles](delivery-roles.md). Preserve evaluation order, diagnostics,
spans, public APIs, bytecode, tags and accounting. Never weaken a test to fit a
cleanup. Report behavior changes for separate review instead of applying them.

Run the [relevant checks](../project/dev-standard.md) and repeat affected passes.
When preparing a PR, record passes and reviewer mode at the resulting head.
Complete verification, including the [six PR audits](../project/delivery.md#required-pr-audits),
before [code review](reviewer.md).
