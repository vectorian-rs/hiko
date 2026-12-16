# Delivery roles

Read [delivery](../project/delivery.md) and [run or resume the issue](issue-cycle.md).
Use [AGENTS.md](../../AGENTS.md) for the active host. Roles are responsibilities,
not separate tools or sessions. Record role changes; self-review is never independent.
Agents never approve, merge, release or publish artifacts.

## Lead

Own the issue body and checkpoint. Select an eligible issue, check dependencies
and file ownership, and reuse its PR. Ground the plan in source: name what to
reuse or remove, specify observable checks and select plan and implementation
[lenses](../project/delivery.md#lenses). Explain omissions. Recommend answers to
maintainer decisions;
settle routine details from the [standard](../project/dev-standard.md).

Resolve findings and update the stage. Stop work for [material revisions](../project/delivery.md#invariants).
Verify [Gate 1](../project/delivery.md#who-approved), grant [claims](../project/delivery.md#messages)
in order and prevent overlapping writers. Do not build as lead; switch to a
claimed worker role first. Check [Ready](../project/delivery.md#ready) and send
`ready #<pr> <head sha>`. Confirm merge before [closing out](../project/delivery.md#rollout).

## Worker

Check [authority](../project/delivery.md#roles) and your claim. Implement only
the assigned section using its paths, patterns and checks. Document new decisions
in the first commit. Open or reuse one PR against main. Never change the plan.

Coordinate [all six audits](../project/delivery.md#required-pr-audits) during
verification. Apply in-scope fixes and refresh the [checkpoint](../project/delivery.md#verification-checkpoint)
at the final head. Return material changes to the lead. Post results signed `— <your name> (agent)` and
send [done or blocked](../project/delivery.md#messages) with the link or reason.

## Lens reviewer

Read the named plan revision and relevant code; for implementation, inspect the
complete diff at the named head. Review only your assigned [lens](../project/delivery.md#lenses).
Post one signed comment naming the target, one demonstrated finding per line:

`<lens>-<n> | blocking/advisory | D-id | input → wrong result | smallest fix`

Block wrong, unsafe or unexplained changes. Otherwise advise. If none, report
`<lens>: none`. Sign `— <your name> (agent)`. Recheck affected paths after fixes.

## External reviewer

Review the PR against acceptance and design, then check for bugs. Use the lens
format above with `external`, plan revision and head. Recheck fixes.
Comments only; never push.
