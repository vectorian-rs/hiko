# Coding agent workflow

## Entry points

[AGENTS.md](../../AGENTS.md) routes tasks to [roles](../../prompts/index.md),
[delivery rules](delivery.md) and the [development standard](dev-standard.md).
Codex uses [instruction discovery](https://learn.chatgpt.com/docs/agent-configuration/agents-md).
Claude [imports](https://code.claude.com/docs/en/memory#share-one-file-with-other-coding-tools)
the same rules through [CLAUDE.md](../../CLAUDE.md). Other hosts can read them directly.

## Agent-talk onboarding proposal

This is a mapping for a planner, not an installed workflow. Use the
[prompt catalog](../../prompts/index.md) to select Hiko inputs. The planner selects
prompts and files. The executor receives the task, not a reading list.

| Task | Reuse from agent-talk | Keep from Hiko |
| --- | --- | --- |
| Implement | Implement code | Developer constraints, affected contracts and tests |
| Write or simplify docs | Write documentation for procedures | Writer instructions, simplification section for edits, documentation rubric |
| Review docs | Review documentation, with project-specific checks adapted | Read-only documentation audit and rubric |
| Review simplicity | Review simplicity | Code simplifier checks for Rust, policy, cancellation and accounting |
| Apply cleanup | Simplify code with Review simplicity and explicit edit scope | Coordinator-only edits and verification from the simplify skill |
| Review correctness | No equivalent in the five prompts compared | Code-review skill and reviewer checks |

Use the Markdown body of each selected skill without its discovery front matter.
Keep one copy of each pass when combining prompts. Prefer Hiko’s explicit Rust
matches over a mechanical rewrite to satisfy a nesting limit. Keep the issue cycle,
delivery roles, six PR audits and optional specialist tasks project-specific.

For example, to simplify a paragraph about call counts, supply the paragraph,
the matching fixture and the relevant measurement definition. Limit edits to
that paragraph. Check that the revision, count and distinction between emitted
and executed calls survive. A separate reviewer receives the diff, evidence and
rubric without edit permission.

Use paths in workflow configuration. In a plan, identify each exported prompt
by the first 12 hexadecimal digits of SHA-256 over its exact bytes. Recompute
after adaptation. Reject missing inputs or mismatched IDs before starting.
Keep the effective scope and acceptance checks on the task. Commands and human
decisions need no prompts.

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

## Review map

For committed changes in a trusted clone, install the tooling-only parser once
with `bun install --cwd scripts/review-map --frozen-lockfile --ignore-scripts`.
From the repository root, compare two **commit endpoints** (use the merge base
as BASE for PRs). Local edits need separate review.

```sh
bun scripts/review-map.ts BASE HEAD
bun scripts/review-map.ts BASE HEAD --packet pat_value_names
bun scripts/review-map.ts BASE HEAD --packet fit_expr --expand
```

Start with the JSON summary. `--inventory` lists files, crate manifests, module
names, move candidates and each change ID. File labels are initial queues, not
assignments. Repeat `--own ID=responsibility` to route units explicitly. Conflicting
owners fail. Record each pass in the issue; the tool never certifies completion.

Use `--symbols` for the head index or `--duplicates` for bounded structural leads.
Repeat `--packet NAME` to include additional implementations, tests and deleted
symbols. Only the first seed expands one hop to possible callers and dependencies.
Add contracts or non-Rust inputs with `--source PATH`. For example:

```sh
bun scripts/review-map.ts BASE HEAD --packet pat_value_names \
  --packet collect_pat_bound_names --packet pattern_names --source AGENTS.md
```

Expand by symbol (qualify ambiguous names with
`path:name`), not by line count. Use `--expand` for large items and generated
content. Use `git diff --no-renames BASE HEAD` for the complete comparison.
Review each hunk or file-only change under one primary responsibility. Share
unchanged callers, tests and contracts across packets. Inspect unassigned work,
unsupported syntax, changed attributes and moved items' new scopes directly.
Verify generated outputs from their sources per the [standard](dev-standard.md);
never hide scanner, grammar, query or binding changes behind a parser summary.

Syntax edges and structural matches are leads, not proof of resolution, equivalent
behavior or savings. Check order, effects, work charges and refusal paths. For
example, compare ordered and unique binder collection before sharing a walk.
For contextual literals check both entry and imported constant folding, not just
inference tests. Use `--semantic` only with an installed rust-analyzer on a trusted,
clean matching checkout. The probe targets local Rust 2024 libraries with
`src/lib.rs` and the first seed. It requests references, hover, implementations
and the first parameter's type definition (otherwise the symbol's). No feature
selection, build scripts, proc macros or external crates. Empty or unresolved
results do not prove absence. The Git comparison itself needs no analyzer.

`--cache` opts into a private, disposable `~/.hiko-review-map`. Parsed items can
survive unrelated edits. Use `--packet NAME --cache --lens reuse --features default`
and optionally `--finding 'check order'` for non-sensitive notes. Lens and feature
labels distinguish review contexts; they do not enable Cargo features. Any tree
change invalidates notes conservatively because syntax hints can miss dependencies.
Delete the directory to reset. No remote storage or source snapshots.

Use Git with `check-attr --source` and local objects. Inspect local attribute
overrides and Git warnings; use a clean clone when they might affect classification.
A Git command exceeding 30 seconds or 64 MiB per stream fails, as does a JSON
report over 32 MiB. Compare smaller ranges or split requests if limits are reached.

Read-only reviewers can split frontend, compiler and runtime inspection, then
trace cross-component behavior. Retain the full diff and all passes. One writer
consolidates fixes and regenerates affected packets. Local cache hits can inform
the next pass, never transfer a verdict, approval or evidence to a new head.

## Run or resume an issue

Ask: “Implement #191 through a review-ready PR. Resume from its
[checkpoint](delivery.md#verification-checkpoint).” This is the
[assignment](delivery.md#assignments); follow the [issue cycle](../../prompts/issue-cycle.md).

## Choosing a role

Role names are prompt conventions, not host commands or subagent types.
Name the role and target, e.g. “Use the reviewer role on this branch. Check
cancellation.” A task does not replace an assigned [delivery role](../../prompts/delivery-roles.md).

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
