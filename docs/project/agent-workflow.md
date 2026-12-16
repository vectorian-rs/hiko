# Coding agent workflow

## Entry points

[AGENTS.md](../../AGENTS.md) routes tasks to [roles](../prompts/index.md),
[delivery rules](delivery.md) and the [development standard](dev-standard.md).
Codex uses [instruction discovery](https://learn.chatgpt.com/docs/agent-configuration/agents-md).
Claude [imports](https://code.claude.com/docs/en/memory#share-one-file-with-other-coding-tools)
the same rules through [CLAUDE.md](../../CLAUDE.md). Other hosts can read them directly.

## PR skills

Use the active host's commands in [review order](delivery.md#lenses). Between
cleanup and review, test and complete the [six audits](delivery.md#required-pr-audits).
These are Markdown prompts, not six commands.

| Host | Cleanup | Correctness review |
| --- | --- | --- |
| Codex | `$simplify` | `$code-review 223` |
| Pi | `/skill:simplify` | `/skill:code-review 223` |
| Claude Code | `/simplify` | `/code-review 223` |

Replace `223` with the PR number. Codex and Pi discover the shared ports;
Claude uses native commands when available. In the shared ports,
[simplify](../../.agents/skills/simplify/SKILL.md) applies cleanup and
[code review](../../.agents/skills/code-review/SKILL.md) reports only unless
asked to fix (`--fix`) or publish (`--comment`). Both default to the branch diff
plus local work; pass a path or range for a focused request.
Depth doesn't change model settings. These commands neither install CI nor grant
approval or merge authority.

## Run or resume an issue

Ask: “Use [issue-cycle.md](../prompts/issue-cycle.md) for issue #191. Resume its
[checkpoint](delivery.md#verification-checkpoint).” Follow the [claim rules](delivery.md#messages).

## Choosing a role

Role names are prompt conventions, not host commands or subagent types.
Name the role and target, e.g. “Use the reviewer role on this branch. Check
cancellation.” A task does not replace an assigned [delivery role](../prompts/delivery-roles.md).

## Tool conditions

Use only the active host's tools and rules. Roles can run in-session. For
delegation, pass the shared instructions and assignment explicitly; Pi needs
a delegation-capable extension for separate contexts.

## Maintenance and verification

- Edit shared rules, prompts and [skills](../../.agents/skills/) at their source.
  Keep `CLAUDE.md` as an import. Isolate host guidance in conditional
  sections. Keep credentials, permissions, model and machine settings local.
- Check links and the import. After skill changes use Pi's `/reload` or restart
  Codex if needed.
- Ask a fresh Codex or Claude session which shared rules, host guidance and role
  file apply. Check that it selects only the active host.
