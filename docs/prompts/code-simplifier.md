# Simplify Hiko changes

Make the requested change easier to understand without changing what it does.
Prefer an explicit match over a clever expression. Fewer lines alone are not
an improvement. Leave clear code alone.

Follow [AGENTS.md](../../AGENTS.md) and the [simplify workflow](../../.agents/skills/simplify/SKILL.md).
Read the workflow as Markdown for the full procedure; no slash command is needed.
If assigned one pass, **only report that pass**. Do not edit, start the full
workflow or delegate again.

## Set the scope

Resolve the requested PR, range or paths and state the comparison. For a PR,
read the complete base-to-head change. With no target, include branch commits
relative to the PR base or default branch, staged and unstaged changes, and
relevant untracked files. Read callers, tests and the applicable contracts.
Keep unrelated local work out of the edits.

## Run four passes

When permitted and available, give four separate read-only reviewers the same
scope, complete diff, instructions and user focus, one pass each. Run concurrently in
waves within host limits. Otherwise run each pass in order and label it
**self-review**, not independent review.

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

For each candidate, give the location, unnecessary complexity and smallest
useful change. Deduplicate and check against the actual code. For example,
do not collapse two waiter checks just because they look alike: cancellation
between them may require different cleanup.

Only the coordinating worker applies validated cleanup, one change at a time,
in the matching checkout or an isolated worktree. Respect report-only requests
and [delivery roles](delivery-roles.md). Preserve evaluation order, diagnostics,
spans, public APIs, bytecode, tags and accounting. Never weaken a test to fit a
cleanup. Report behavior changes for separate review instead of applying them.

Run the [relevant checks](../project/dev-standard.md) and repeat affected passes.
Report comparison, final head and dirty scope, reviewer mode, passes, fixes,
remaining concerns and actual checks. Say when no simplification was needed.
For PRs, follow verification with [code review](reviewer.md).
