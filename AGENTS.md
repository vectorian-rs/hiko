# Hiko agent instructions

Hiko is an SML-derived scripting language in Rust: syntax → type inference →
bytecode → VM. Use this file as the core. Follow the [development standard](docs/project/dev-standard.md).

## Shared roles

Select context once, in this order. A role sets responsibility. A task states the
outcome, scope and acceptance checks. Neither changes permissions or human gates.

1. Choose the assigned role and task in the [catalog](docs/prompts/index.md).
   For [delivery](docs/project/delivery.md), keep the assigned delivery role.
2. Supply the selected prompts and applicable rules. Before adding or reorganizing
   pages, read [how to document Hiko](docs/project/how-to-document-hiko.md).
3. Use the [docs index](docs/index.md) to find the relevant contracts and evidence.
   Check behavior against source and tests. Treat links as citations, not imports.

Do not load prompts recursively. The coordinator selects each required PR pass
below. A reviewer assigned one pass reports only that pass.

## Issue cycle

For tracked implementation, [run or resume](docs/prompts/issue-cycle.md) one
issue/PR per session. A direct [assignment](docs/project/delivery.md#assignments)
is enough to start approved work. Do not request a claim or wait for a label or
lead grant. Carry the task through fixes, verification and a review-ready PR.
Keep evidence on the issue. The maintainer approves revisions and merges PRs.

## Working rules

- Stay in scope. Preserve unrelated work, public behavior, diagnostics, spans
  and ABI-sensitive runtime encodings unless explicitly changing them. Sync docs
  and generated files.
- Write tooling and ad hoc automation in TypeScript with Bun. Pass argument
  arrays to `Bun.spawn`.
- Start Rust checks with the affected crate; check the workspace for cross-crate
  changes. CI runs `bun scripts/lint.ts` and default/all-feature tests. For docs
  check local links and instruction references. Report results, checks run and limits.
- In PRs, issues and docs, support call-path, allocation and cost claims with
  [measurement commands and output](docs/measurements/call-paths.md)
  (`hiko disasm --calls`, `hiko probe` or a benchmark) or label them **unmeasured**.

For large changes use the optional [review map](docs/project/agent-workflow.md#review-map).
Keep generated outputs tracked and verified; omit their bulk from initial context,
not from review coverage. Cached findings never constitute current-head evidence.

## Required PR skills

For every PR, including docs, the worker (or PR preparer outside the cycle) runs
[simplify](.agents/skills/simplify/SKILL.md) → [six audits](docs/project/delivery.md#required-pr-audits)
and applicable tests → [code-review](.agents/skills/code-review/SKILL.md).
These skills cover simplicity and correctness, not other selected lenses or
required independent review. Keep PRs in draft until [Ready](docs/project/delivery.md#ready).

Delegate read-only passes in waves within host limits when supported and
permitted. Otherwise run all passes sequentially and label self-review. Only
the coordinator applies fixes. Repeat affected checks and reviews; record scope,
passes, mode, findings, fixes and checks at the final head.

## Conditional tool guidance

Use only the active host's instructions and configuration, not those of a tool
mentioned or installed. See [agent workflow](docs/project/agent-workflow.md).

### When running in Codex

Follow the supplied instruction chain, nested files and overrides. Open the selected
role and relevant topics explicitly, without Claude imports. Use `$simplify` and
`$code-review` or read the shared skills directly. Record native review help.

### When running in Pi

Use shared `AGENTS.md` and `.agents/skills/` discovery. Invoke `/skill:simplify` and
`/skill:code-review`; use `/reload` after skill changes.

### When running in Claude Code

`CLAUDE.md` imports this file via `@AGENTS.md`. Respect loaded Claude rules;
use `/memory` when troubleshooting. Use native `/simplify` and `/code-review` when available,
otherwise the shared ports. The same order and evidence rules apply.
