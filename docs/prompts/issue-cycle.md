# Issue cycle

Follow [delivery](../project/delivery.md#default-issue-cycle) in your assigned
[role](delivery-roles.md). The issue, not the conversation, is the record.

## Start or resume

At startup, handoff or context reset, reopen the issue, comments and
[checkpoint](../project/delivery.md#verification-checkpoint). Compare main,
branch and PR head. Check revision, Gate 1 and active writers. Resume the first
unfinished step; reuse only [current evidence](../project/delivery.md#ready).

## Plan

Choose one eligible leaf issue, respecting priority, merged dependencies and
file ownership. Review its scope, decisions and observable acceptance checks
against source. Run selected plan reviews. Require [maintainer approval](../project/delivery.md#who-approved)
for this issue and revision, including in a batch.

## Implement

After Gate 1, proceed directly with the [assignment](../project/delivery.md#assignments).
Do not wait for a separate handoff between sections or after reapproval.
Use one branch and PR against main; reuse either when present. Reproduce bugs
first where applicable. Sync docs and generated files. Only the lead revises the plan;
material changes require reapproval.

## Verify and retry

[Run the skills in order](../project/delivery.md#lenses). Between them run
focused checks first, then required workspace, plan and CI checks. Verify
[all six areas](../project/delivery.md#required-pr-audits). Other selected
reviews may overlap on a frozen head. Run independent checks even after a failure.
Record every outcome in the [checkpoint](../project/delivery.md#verification-checkpoint).
Fix in-scope failures and repeat affected checks and reviews without weakening
acceptance. Recheck approval and scope before pushing. [Refresh evidence](../project/delivery.md#ready)
at each head and justify any carryover.

## Present and advance

Compare the checkpoint with [Ready](../project/delivery.md#ready). Stop at an
unresolved blocker or human gate with the next action recorded. Only the maintainer merges.
After confirming the merge, follow [rollout](../project/delivery.md#rollout).
