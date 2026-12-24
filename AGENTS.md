# Hiko agent instructions

Hiko is an SML-derived language in Rust: syntax → types → bytecode → VM.
Follow the [development standard](docs/project/dev-standard.md).

## Shared roles

The coordinator selects context once. Links are citations, not imports.

1. Select the assigned role and task in the [catalog](prompts/index.md).
   Keep the assigned [delivery](docs/project/delivery.md) role, permissions and human gates.
2. Supply the selected prompts, applicable rules and evidence. Never load prompts recursively.
   Read the [documentation guide](docs/project/how-to-document-hiko.md) before adding or reorganizing pages.
3. Find contracts through the [docs index](docs/index.md). Check behavior against source and tests.

## Issue cycle

[Run or resume](prompts/issue-cycle.md) one tracked implementation issue and PR per session.
A direct [assignment](docs/project/delivery.md#assignments) starts approved work.
No claim, label or lead grant is needed. Fix and verify through a review-ready PR.
Record evidence on the issue. The maintainer approves revisions and merges PRs.

## Working rules

- Stay in scope. Preserve unrelated work, behavior, diagnostics, spans and ABI encodings unless explicitly changing them.
- Sync docs and generated files. Verify generated outputs even when omitted from initial context.
- Use TypeScript with Bun for tools and one-off scripts. Pass argument arrays to `Bun.spawn`.
- Check the affected Rust crate first, then the workspace for cross-crate changes.
  CI runs `bun scripts/lint.ts` and default/all-feature tests. Check local links and instruction references for docs.
- Report results, checks and limits. In PRs, issues and docs, support call-path, allocation and cost claims
  with [commands and output](docs/measurements/call-paths.md) or label them **unmeasured**.

## Required PR skills

For every PR, including docs, the worker or PR preparer coordinates these passes in order:

1. [Simplify](.agents/skills/simplify/SKILL.md).
2. Run [all six audits](docs/project/delivery.md#required-pr-audits) and applicable tests.
3. Run [code review](.agents/skills/code-review/SKILL.md).

These cover simplicity and correctness, not other selected lenses or independent review.
Keep PRs in draft until [Ready](docs/project/delivery.md#ready).

Delegate read-only passes in waves within host limits when supported and permitted.
Otherwise run each pass sequentially and label self-review. Reviewers report only their assigned pass.
Only the coordinator applies fixes. Repeat affected checks and reviews.
Record scope, passes, mode, findings, fixes and checks at the final head.
Cached findings are not current evidence. The [review map](docs/project/agent-workflow.md#review-map) is optional.

## Conditional tool guidance

Use only the active host’s instructions and configuration.

- **Codex:** Follow the instruction chain, nested files and overrides. Open selected roles and topics explicitly, without Claude imports.
  Use `$simplify` and `$code-review` or the shared skills. Record native review help.
- **Pi:** Use `AGENTS.md` and `.agents/skills/` discovery. Invoke `/skill:simplify` and `/skill:code-review`. Use `/reload` after skill changes.
- **Claude Code:** `CLAUDE.md` imports this file. Respect loaded Claude rules. Troubleshoot with `/memory`.
  Use native `/simplify` and `/code-review` when available, otherwise the shared ports.
