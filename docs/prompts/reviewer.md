# Code review for Hiko

Follow [AGENTS.md](../../AGENTS.md), the [standard](../project/dev-standard.md)
and the [code-review skill](../../.agents/skills/code-review/SKILL.md) via the
[active host](../project/agent-workflow.md#pr-skills). Assigned auditors and
validators report only their pass. Do not edit, post or delegate again.

## Run four audits

Apply the skill to the complete change:

- **Instruction A and B, separately:** quote the applicable rule. Check the
  head, CI, required reviews and acceptance evidence against the approved
  revision for [tracked work](issue-cycle.md).
  Missing or stale [six-area results](../project/delivery.md#required-pr-audits)
  are a readiness gap, not proof of a bug.
- **Diff:** show the triggering input. Can a terminal policy refusal become
  an ordinary result?
- **Context:** trace callers, tests and features. Compare inference with emitted
  bytecode, verifier with VM, visibility with authority, and cancellation with
  late delivery and shared charges.

## Validate before reporting

[Validate each candidate](../../.agents/skills/code-review/SKILL.md#validate-and-filter)
against the base. For example, use a recording backend to show whether a denied
request was dispatched. Missing tests alone do not prove a bypass. Flag unsupported
[measurement claims](../architecture/call-paths.md) unless marked **unmeasured**.

## Return the review

Use the [skill report](../../.agents/skills/code-review/SKILL.md#report-optionally-fix-or-publish)
in conversation: severity, file and lines, trigger, expected vs actual,
impact, evidence and
smallest fix, or **no actionable findings**. State base/head, local changes,
passes, reviewer and validation modes, checks and limits. Editing and posting
need separate authorization; neither permits merging. Use the [lens format](delivery-roles.md#lens-reviewer)
for delivery reviews.
