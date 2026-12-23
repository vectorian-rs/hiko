# Pi · L — Library and domain decisions

- On integrated main reconcile #272 A1–A8. Map each compiler export to its
  owner, signature, outcome and executable evidence. Identify missing checks,
  not just missing name matches. Require both VM configurations, the #418
  minimal-feature matrix, default/all features, extensions, CLI and sealed use.
- Recheck [stdout #410](https://github.com/vectorian-rs/hiko/issues/410) before
  sign-off. #412 and the separate benchmark runner #409 have invalid prior
  measurements. No retries here. Each needs new authorization, an exclusive
  quiet window and independent verification. Never substitute #415 or pool runs.
  Benchmark tooling is not itself a release commitment.
- After #272, compare [validated identifiers](../../../examples/language-design/domain/validated_identifiers.hml)
  with #273 A1–A4. Ask the maintainer to settle Q2 (domain and time invariants)
  and Q3 (S3 pilot), or explicitly defer remaining work. Do not treat #290 or
  #384 as the whole pilot. A retained pilot needs its own approved revision.

Return evidence to [the tracker](index.md#serial-status-updates).
