# Hiko agent prompts

Start with [AGENTS.md](../../AGENTS.md). Name a role or prompt and the target.
Task prompts do not change delivery authority, required passes or human gates.

## Issue cycle

[Run or resume one issue](issue-cycle.md) from its recorded checkpoint.

## Delivery roles

| Assignment | Prompt |
| --- | --- |
| `lead` | [Plan and coordinate](delivery-roles.md#lead) |
| `worker` | [Implement a claimed section](delivery-roles.md#worker) |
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
| `docs-simplifier` | [Shorten docs](docs-writer.md#simplify-existing-docs) |
| `axis-audit` | [Trace architectural boundaries](axis-audit.md) |
| `language-reviewer` | [Test language rules](language-audit.md) |
| `design-reviewer` | [Check whitepaper claims](language-audit.md#whitepaper-review) |
| `resource-audit` | [Reconcile charges and lifetimes](resource-audit.md) |
| `authority-audit` | [Test grants and refusals](authority-audit.md) |
| `performance-audit` | [Measure costs and growth](performance-audit.md) |
| `docs-reviewer` | [Verify documentation](docs-audit.md) |

## Required PR skills

Every PR, including docs: use the [host commands](../project/agent-workflow.md#pr-skills)
in [review order](../project/delivery.md#lenses). Prompts guide these passes,
not extra review rounds.

| Step | Workflow |
| --- | --- |
| `simplify` | [Apply cleanup](../../.agents/skills/simplify/SKILL.md) |
| Verify | [Check all six areas](../project/delivery.md#required-pr-audits) and run applicable tests |
| `code-review` | [Report validated findings](../../.agents/skills/code-review/SKILL.md) |

## Audit reports

Use the [PR scope](../project/delivery.md#required-pr-audits) or requested
standalone target. If none, state your
chosen scope and exclusions. Report confirmed findings by severity: file and
symbol or section, expected vs actual, evidence, impact and smallest fix.
Separate untested cases. Give the exact revision,
commands, results and limits. [Measure](../architecture/call-paths.md) call paths,
allocations and costs or mark them **unmeasured**. Audits are read-only; return
results to the requester. Fixes and publication need separate authorization.
