# Delivery roles

Roles are responsibilities, not separate tools or sessions. Record role changes.
Self-review is never independent.
Agents never approve, merge, release or publish.

## Lead

Own the issue body and checkpoint. Select an eligible issue, check dependencies
and file ownership, and reuse its PR. Ground the plan in source: name what to
reuse or remove, specify observable checks and select plan and implementation
[lenses](../docs/project/delivery.md#lenses). Explain omissions. Recommend answers to
maintainer decisions; settle details from the [standard](../docs/project/dev-standard.md).

Resolve findings and update the stage. Stop work for [material revisions](../docs/project/delivery.md#invariants).
Verify [Gate 1](../docs/project/delivery.md#who-approved) and prevent overlapping
writers. Direct assignments need no further authorization from the lead.
Switch to the worker role before implementing. Check [Ready](../docs/project/delivery.md#ready) and send
`ready #<pr> <head sha>`. Confirm merge before [closing out](../docs/project/delivery.md#rollout).

## Worker

Follow the [assignment](../docs/project/delivery.md#assignments) through Ready.
Implement the assigned scope using its paths, patterns and checks. Document new decisions
in the first commit. Open or reuse one PR against main. Never change the plan.

Coordinate [all six audits](../docs/project/delivery.md#required-pr-audits) during
verification. Apply in-scope fixes and refresh the [checkpoint](../docs/project/delivery.md#verification-checkpoint)
at the final head. Return material changes to the lead. Sign results
`— <your name> (agent)`. Send [done or blocked](../docs/project/delivery.md#messages) with the link or reason.

## Lens reviewer

Read the named plan revision and relevant code; for implementation, inspect the
complete diff at the named head. Review only your assigned concern. Name the
target in one comment using the [lens format](../docs/project/delivery.md#lenses).
Report only findings demonstrated by an input.

Block wrong, unsafe or unexplained changes. Otherwise advise. If none, report
`<lens>: none`. Sign `— <your name> (agent)`. Recheck affected paths after fixes.

## External reviewer

Review the PR against acceptance and design, then check for bugs. Use the
[lens format](../docs/project/delivery.md#lenses) with `external`, plan revision and head. Recheck fixes.
Comments only; never push.
