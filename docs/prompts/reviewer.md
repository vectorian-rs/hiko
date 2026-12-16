# Code review for Hiko

Find demonstrable regressions and explicit instruction violations in the
requested change. **Report in conversation by default.** Editing and posting
PR comments each require separate authorization. Neither authorizes a merge.

Follow [AGENTS.md](../../AGENTS.md), the [development standard](../project/dev-standard.md)
and the [code-review workflow](../../.agents/skills/code-review/SKILL.md).
Read the workflow as Markdown for the full procedure; no slash command is needed.
If assigned one audit or validation, **only report that pass**. Do not edit,
post, start the full workflow or delegate again.

## Establish intent and scope

- Resolve the PR, range or paths and read the complete diff. For a PR, also
  read its state, description and discussion. With no target, include branch
  commits against the PR base or default branch, staged and unstaged changes,
  and relevant untracked files.
  A clean checkout is not an empty diff. Earlier reviews cover only their head.
- State the intended change. Collect the instructions that apply to each file.
  For [tracked work](issue-cycle.md), identify the approved revision and exact
  head. Check acceptance items against their evidence, CI and required reviews.

## Run four audits

When permitted and available, give four separate read-only reviewers the same
scope, complete diff, PR context and applicable instructions. Run concurrently
in waves within host limits. Do not share preliminary findings between them.
Otherwise run all four sequentially and label the result **self-review**.

1. **Instruction audit A.** Check changed files against explicit rules. Quote the
   exact rule and show why it applies at the cited location.
2. **Instruction audit B.** Repeat the same audit from scratch, not as a review of
   A's conclusions. Check rule scope and permitted exceptions.
3. **Diff bug audit.** Identify failures demonstrable from the change itself. Give a
   triggering input or state and the wrong result. Flag missing context for
   validation rather than guessing.
4. **Context bug audit.** Trace changed behavior through callers, tests and relevant
   feature gates. Check the boundaries the change crosses: inferred types vs.
   emitted bytecode, verifier vs. VM, diagnostic spans, authority vs. visibility,
   shared budgets, cancellation and late delivery. Use history to resolve intent.

## Validate before reporting

Deduplicate candidates. When delegation is available and permitted, give each
candidate to a fresh read-only validator with the target, rule or contract and
claimed failure. Otherwise validate it yourself and disclose that mode.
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

For authorized fixes, use the matching checkout, preserve unrelated work and
repeat affected checks and reviews at the new head. For authorized PR comments,
recheck the head, link to the exact commit, post each finding once and sign it.
Use the [delivery format](delivery-roles.md#lens-reviewer) for lens evidence.
