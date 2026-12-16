# Issue cycle

Follow [delivery](../project/delivery.md#default-issue-cycle) in your assigned
[role](delivery-roles.md). The issue, not the conversation, is the record.

## Start or resume

At startup, handoff or context reset, reopen the issue, comments and
[checkpoint](../project/delivery.md#verification-checkpoint). Compare main,
branch and PR head. Confirm revision, Gate 1, stage and claim. Resume the first
unfinished step; reuse only [current evidence](../project/delivery.md#ready).

## Plan

Choose one eligible leaf issue, respecting priority, merged dependencies and
file ownership. Review its scope, decisions and observable acceptance checks
against source. Require [maintainer approval](../project/delivery.md#who-approved)
for this issue and revision, including in a batch.

## Implement

[Claim](../project/delivery.md#messages) one section at a time. Reuse its PR
against main. Reproduce bugs first where applicable. Keep docs and generated
files in sync. Only the lead revises the plan; material changes require reapproval.

## Verify and retry

[Run the skills in order](../project/delivery.md#lenses). Between them check
[all six areas](../project/delivery.md#required-pr-audits), focused tests, then
required workspace, plan and CI checks. Record all outcomes. Fix in-scope
failures and repeat affected checks and reviews without weakening acceptance.
Recheck approval, stage and claim before pushing. Refresh evidence at each head.

## Present and advance

Check [Ready](../project/delivery.md#ready) against the checkpoint. Stop at a
blocker or human gate with the next action recorded. Only the maintainer merges.
After confirming the merge, follow [rollout](../project/delivery.md#rollout).
