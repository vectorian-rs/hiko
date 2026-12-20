# Release rehearsal audit

Use the [audit report format](index.md#audit-reports) and [rollout rules](../project/delivery.md#rollout).
Pin a candidate SHA, platform, compiler, feature set, lock and policy. Do not tag,
publish, bump versions, install tools or change the real cache.

1. Compare workspace and CLI versions, release tags, changelog sections and
   migration notes. List breaking changes and missing consumer guidance.
2. Use a disposable checkout, isolated cache and loopback fixtures. Distinguish
   a cold local install from a seeded offline build. Verify missing, corrupt and
   repaired entries, offline check/run and example output. Never fetch a repair
   during an offline check.
3. Compare live and sealed behavior after removing original sources in the
   fixture. Check denials and missing artifacts. Distinguish artifact generation
   from running the binary. Report unavailable environments and skipped gates.
4. Check default, all-feature, provider and partial-build evidence at the exact
   candidate. List uncovered platforms, owners and release decisions separately
   from defects. A rehearsal does not authorize release.
