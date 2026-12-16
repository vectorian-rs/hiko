# Hiko agent prompts

Start with [AGENTS.md](../../AGENTS.md). Ask for a role or give the prompt path
and target in plain language. Selecting a prompt does not replace required PR commands.
Read the prompts and topic docs required for your assignment.

## Required PR skills

Every PR, including documentation changes, follows **simplify → verify →
code-review**. Verify includes [six required PR audits](../project/delivery.md#required-pr-audits).
The skills define the full passes and options; using a prompt does not add another
review round or waive any [required review](../project/delivery.md#lenses).

| Task | Prompt | Shared workflow | Default action |
| --- | --- | --- | --- |
| `simplify` | [code-simplifier.md](code-simplifier.md) | [simplify](../../.agents/skills/simplify/SKILL.md) | The coordinating worker applies behavior-preserving cleanup and verifies it. |
| `code-review` | [reviewer.md](reviewer.md) | [code-review](../../.agents/skills/code-review/SKILL.md) | Report validated defects without editing or posting. |

Examples:

- “Use `docs/prompts/code-simplifier.md` on this branch. Focus on duplicate VM checks.”
- “Use `docs/prompts/reviewer.md` on PR #123. Check cancellation and accounting.”

Record the actual passes, reviewer mode and final head. For host commands see
[agent workflow](../project/agent-workflow.md#pr-skills).

## Issue cycle

Use [issue-cycle.md](issue-cycle.md) to plan, implement, verify, present and
advance one issue at a time. Example: “Use `docs/prompts/issue-cycle.md` for
issue #191; resume its checkpoint.” Plan approval and PR merge remain human
checkpoints.

## Delivery roles

For [delivery work](../project/delivery.md), use the assigned role. The task
prompts below refine its focus without changing its authority or claims.

| Role | Instructions |
| --- | --- |
| `lead` | [delivery-roles.md: Lead](delivery-roles.md#lead) |
| `worker` | [delivery-roles.md: Worker](delivery-roles.md#worker) |
| `lens-reviewer` | [delivery-roles.md: Lens reviewer](delivery-roles.md#lens-reviewer) |
| `external-reviewer` | [delivery-roles.md: External reviewer](delivery-roles.md#external-reviewer) |

## General roles

| Role | Prompt | When to use |
| --- | --- | --- |
| `developer` | [developer.md](developer.md) | Implement and validate a change. |
| `reviewer` | [reviewer.md](reviewer.md) | Review a change for defects and regressions. |
| `docs-writer` | [docs-writer.md](docs-writer.md) | Write or update documentation against current implementation facts. |

## Specialist roles

| Role | Prompt | When to use |
| --- | --- | --- |
| `code-simplifier` | [code-simplifier.md](code-simplifier.md) | Simplify changed code without changing behavior. |
| `axis-audit` | [axis-audit.md](axis-audit.md) | Trace architectural boundaries and identify untested combinations. |
| `docs-simplifier` | [docs-writer.md: Simplify](docs-writer.md#simplify-existing-docs) | Shorten documentation while preserving meaning and caveats. |
| `docs-reviewer` | [docs-audit.md](docs-audit.md) | Assess the accuracy and usability of the documentation set. |
| `language-reviewer` | [language-audit.md](language-audit.md) | Test language rules with accepted and rejected programs. |
| `design-reviewer` | [language-audit.md: Whitepaper](language-audit.md#whitepaper-review) | Check the whitepaper's design claims against the implementation. |
| `resource-audit` | [resource-audit.md](resource-audit.md) | Reconcile limits, charges, refunds and resource lifetimes. |
| `authority-audit` | [authority-audit.md](authority-audit.md) | Test that operations require the intended grants on every route. |
| `performance-audit` | [performance-audit.md](performance-audit.md) | Compare measured costs and growth across revisions. |

## Audit reports

For PR verification, follow the [scope and evidence rules](../project/delivery.md#required-pr-audits).
For a standalone audit, use the requested target and revision. If given no
target, state the scope you choose and any exclusions. Audits are read-only;
follow the assigned role for delivery work.

Report findings in severity order. For each, cite the file and symbol or
section, expected and observed behavior, evidence, impact and smallest fix.
Separate confirmed defects from untested cases. Give the exact revision,
commands, results and limitations. Back call-path, allocation and cost claims
with [measurement commands and output](../architecture/call-paths.md) or
label them **unmeasured**. Return the report to the requester unless authorized
to publish. Fixes require separate authorization.
