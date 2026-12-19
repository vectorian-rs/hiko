# Maintenance and roadmap audit

Use the [audit report format](index.md#audit-reports). Refresh issue status, PR
heads, CI, branch ancestry and worktree ownership. Inspect dirty diffs without
changing them. Do not delete, claim, publish or merge anything during the audit.

- For each suspected leftover, distinguish merged commits, unmerged changes,
  generated drift and active work. A closed issue does not prove a clean tree.
- For a flaky check, separate contract assertions from timing or fixture noise.
  Record the triggering configuration, isolated control and what remains unknown.
  For feature gaps compare documented availability with compiled and granted APIs.
- Group remaining work by dependency and acceptance proof, not issue count.
  Check syntax, stdlib, CLI, manifest, policies, lockfiles, bytecode, embedding
  and diagnostics for promised stability. Separate present contracts, proposals
  and future compatibility decisions. Do not change milestone scope.
- Return an ordered list of blockers, follow-ups and evidence needed. Never
  treat missing evidence as proof of a defect or a reason to discard work.
