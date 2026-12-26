# A · Agent 1 · AWS outcomes

Goal: make it possible to tell an empty listing from a failed lookup without
contacting AWS. Start with the [run rules](index.md#starting-and-stopping-a-run)
and [#272 A4–A7](https://github.com/vectorian-rs/hiko/issues/272).

1. Compare [SQS](../../../extensions/hiko-ext-aws/src/SQS.hml),
   [S3](../../../extensions/hiko-ext-aws/src/S3.hml) and
   [CloudWatchAlarms](../../../libraries/Sre-v0.1.0/modules/CloudWatchAlarms.hml)
   against the existing [policy tests](../../../extensions/hiko-ext-aws/tests/policy.rs).
   Keep the change in AWS tests. Reuse existing proofs; add missing public calls,
   starting with SQS.list_queues, not another registration census.
2. Inject bounded responses at the async boundary. Check exact payloads, empty
   lists and classified errors. For optional search assert present, Ok None and
   Err with the predicate skipped. Distinguish invalid service data from an
   invalid native value rejected by the VM. Trace cancellation to the existing
   [provider cancellation tests](../../../crates/hiko-vm/src/extension/provider/cancellation.rs); do not manufacture a catchable library error.
3. Separately exercise a disabled service on the original production path before
   any I/O. Show a changed expected cause fails without enabling real dispatch.

From the repository root with dependencies cached:

```sh
cargo +1.99.1 test --manifest-path extensions/Cargo.toml --locked --offline -p hiko-ext-aws --test policy
```

Report the public call → fixture → observed value or stop for each case. If a
production fix is needed, stop with the reproducer. Hand the test PR to Agent 3.
