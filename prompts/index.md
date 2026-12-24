# Hiko agent prompts

Choose the requested role or the closest match. For tracked work, use the
assigned delivery role and issue cycle. Supply only the relevant task sections:

- **Audit:** include “Audit reports” below.
- **Documentation:** include the [rubric](../docs/project/how-to-document-hiko.md#documentation-rubric).
  For simplification, include the full writer prompt.
- **Review:** pair a full simplicity or correctness review with its skill.
  Give a single-pass reviewer only the assigned pass.

## Issue cycle

[Run or resume one issue](issue-cycle.md) from its recorded checkpoint.

## Delivery roles

| Assignment | Prompt |
| --- | --- |
| `lead` | [Plan and coordinate](delivery-roles.md#lead) |
| `worker` | [Complete an assigned task](delivery-roles.md#worker) |
| `lens-reviewer` | [Review one concern](delivery-roles.md#lens-reviewer) |
| `external-reviewer` | [Review a PR independently](delivery-roles.md#external-reviewer) |

## General roles

| Task | Prompt |
| --- | --- |
| `developer` | [Implement and test](developer.md) |
| `reviewer` | [Find and validate defects](reviewer.md) |
| `docs-writer` | [Document current behavior](docs-writer.md) |

## Specialist roles

| Task | Prompt |
| --- | --- |
| `code-simplifier` | [Simplify changes](code-simplifier.md) |
| `docs-simplifier` | [Simplify docs](docs-writer.md#simplify-existing-docs) |
| `axis-audit` | [Trace architectural boundaries](axis-audit.md) |
| `language-reviewer` | [Test language rules](language-audit.md) |
| `design-reviewer` | [Check whitepaper claims](language-audit.md#whitepaper-review) |
| `resource-audit` | [Reconcile charges and lifetimes](resource-audit.md) |
| `authority-audit` | [Test grants and refusals](authority-audit.md) |
| `performance-audit` | [Measure costs and growth](performance-audit.md) |
| `docs-reviewer` | [Verify documentation](docs-audit.md) |

## Optional standalone audits

These complement, not replace or expand, the six required PR audits.

| Task | Prompt |
| --- | --- |
| Public API consistency and migration | [Public API](public-api-audit.md) |
| Scripting tasks and developer friction | [Ergonomics](ergonomics-audit.md) |
| Offline installation and compatibility | [Release rehearsal](release-audit.md) |
| Technical debt and milestone decisions | [Maintenance and roadmap](maintenance-audit.md) |

## Required PR skills

Use the Markdown body as the portable prompt. A [host command](../docs/project/agent-workflow.md#pr-skills)
runs the same pass, not an extra round. Keep the required PR order and human gates.

| Skill | Shared instructions |
| --- | --- |
| `simplify` | [Apply cleanup](../.agents/skills/simplify/SKILL.md) |
| `code-review` | [Report validated findings](../.agents/skills/code-review/SKILL.md) |

## Audit reports

For PRs follow the [six audit rules](../docs/project/delivery.md#required-pr-audits).
For standalone work use the requested target or state your scope and exclusions.
Report confirmed findings by severity: file and symbol or section, expected vs
actual, evidence, impact and smallest fix. Separate untested cases. Give the revision,
commands, results and limits. [Measure](../docs/measurements/call-paths.md) call paths,
allocations and costs or mark them **unmeasured**. Audits are read-only; return
results to the requester. Fixes and publication need separate authorization.
