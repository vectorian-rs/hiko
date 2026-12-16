# Code review for Hiko

Find demonstrable regressions and explicit instruction violations in the
requested change. **Report in conversation by default.** Editing and posting
PR comments each require separate authorization. Neither authorizes a merge.

Follow [AGENTS.md](../../AGENTS.md), the [development standard](../project/dev-standard.md)
and the [code-review workflow](../../.agents/skills/code-review/SKILL.md).
Coordinators follow the active host’s [PR invocation rules](../project/agent-workflow.md#pr-skills).
If assigned one audit or validation, **only report that pass**. Do not edit,
post, start the full workflow or delegate again.

## Run four audits

Coordinators: follow the workflow for [target selection](../../.agents/skills/code-review/SKILL.md#target-and-options)
and [reviewer assignments](../../.agents/skills/code-review/SKILL.md#separate-audits).
Read the complete change. For [tracked work](issue-cycle.md), identify the
approved revision and exact head. Check acceptance items against their evidence,
CI and required reviews. For PR readiness, flag missing or stale
[six-area evidence](../project/delivery.md#required-pr-audits) as a verification
gap, not a demonstrated bug.

Use these Hiko examples for the workflow’s four passes:

- **Instruction audits A and B** (separate passes): check the applicable rule
  before reporting a violation. For example, a missing benchmark matters when
  the plan requires it, not just because the patch touches the VM.
- **Diff bug audit:** if a changed branch converts a terminal policy refusal
  into an ordinary result, show which input takes that branch.
- **Context bug audit:** trace the affected boundaries through callers, tests
  and feature gates. Compare inferred types with emitted bytecode, verifier
  with VM, module visibility with authority, and cancellation with late
  delivery and shared budget accounting.

## Validate before reporting

Use the workflow's [validation procedure](../../.agents/skills/code-review/SKILL.md#validate-and-filter).
Compare against the base; use a focused reproducer when it resolves doubt.
For example, use a recording backend to check whether a denied request is
actually dispatched. A missing test alone does not establish a policy bypass.

Keep confirmed input-specific failures. Drop unrelated pre-existing defects,
intentional behavior, lint-only noise and preferences. Separate missing evidence
from confirmed defects. Flag call-path, allocation or cost claims lacking both
[measurement output](../architecture/call-paths.md) and an **unmeasured** label.

## Return the review

Lead with validated findings by severity: file and narrow line range, trigger,
expected vs. actual result, impact, evidence and smallest correction. If none
remain, say **no actionable findings**. State base/head, dirty scope, passes,
reviewer and validation modes, checks actually run and material gaps. Self-review
cannot replace a required independent review.

For authorized [fixes or publication](../../.agents/skills/code-review/SKILL.md#report-optionally-fix-or-publish),
refresh evidence after changes and sign published agent comments. Use the
[delivery format](delivery-roles.md#lens-reviewer) for lens evidence.
