# Pi · Q — Release rehearsal

Freeze one integrated SHA. Compare with v0.7.0: CLI and Cargo versions,
changelog, API and policy migration, lockfiles, distribution and bytecode
compatibility. Verify package contents, hashes and documentation. Do not bump
versions just because the release has not been tagged.

Rehearse the documented first run from scratch, missing/corrupt cache refusal,
explicit repair from a local fixture without repinning, locked offline check/run
and a relocated sealed artifact after removing source. Check policy denials
and resource limits. Record the exact commands and outputs, not just exit status.

~~~sh
cargo +1.99.1 test --locked --offline -p hiko-cli --test examples --test offline_compilation --test project_boundary
bun scripts/lint.ts
cargo +1.99.1 test --locked --offline --workspace --no-fail-fast
cargo +1.99.1 test --locked --offline --workspace --all-features --no-fail-fast
~~~

Require Linux and macOS results for the same SHA, including the provider jobs
in [CI](../../../.github/workflows/test.yml). Reconcile Agent 3's independent
report. For each applicable item give PASS, FAIL or BLOCKED with evidence,
owner and next step. Recommend **no-go** for missing required evidence, failed
checks, unresolved scope or open blockers. Otherwise present the candidate and
limitations for a human decision. Do not tag, publish or release.
