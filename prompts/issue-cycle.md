# Issue cycle

Follow [delivery](../docs/project/delivery.md#default-issue-cycle) in your assigned role. The issue, not the conversation, is the record.

## Start or resume

At startup, handoff or context reset, reopen the issue, comments and
[checkpoint](../docs/project/delivery.md#verification-checkpoint). Compare main,
branch and PR head. Check revision, Gate 1 and active writers. Resume the first
unfinished step; reuse only [current evidence](../docs/project/delivery.md#ready).

## Plan

Choose one eligible leaf issue, respecting priority, merged dependencies and
file ownership. Review its scope, decisions and observable acceptance checks
against source. Run selected plan reviews. Require [maintainer approval](../docs/project/delivery.md#who-approved)
for this issue and revision, including in a batch.

## Implement

After Gate 1, proceed directly with the [assignment](../docs/project/delivery.md#assignments).
Do not wait for a separate handoff between sections or after reapproval.
Use one branch and PR against main; reuse either when present. Reproduce bugs
first where applicable. Sync docs and generated files. Only the lead revises the plan;
material changes require reapproval.

## Verify and retry

Keep the [review order](../docs/project/delivery.md#lenses). Between reviews run
focused checks first, then required workspace, plan and CI checks. Verify
[all six areas](../docs/project/delivery.md#required-pr-audits). Other selected
reviews may overlap on a frozen head. Run independent checks even after a failure.
Record every outcome in the [checkpoint](../docs/project/delivery.md#verification-checkpoint).
Fix in-scope failures and repeat affected checks and reviews without weakening
acceptance. Recheck approval and scope before pushing. [Refresh evidence](../docs/project/delivery.md#ready)
at each head and justify any carryover.

## Present and advance

Compare the checkpoint with [Ready](../docs/project/delivery.md#ready). Stop at an
unresolved blocker or human gate with the next action recorded. Only the maintainer merges.
After confirming the merge, follow [rollout](../docs/project/delivery.md#rollout).
