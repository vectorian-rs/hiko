# S · Agent 2 · Offline showcase

Goal: demonstrate useful computation and three distinct failures: rejection by
the type checker, a recoverable error value and a terminal execution stop.
Follow the [run rules](index.md#starting-and-stopping-a-run). Reuse
[existing examples](../../../examples/README.md) before adding scripts under
`examples/showcase/`. Keep assertions in CLI tests; leave the root README to R.

| Demonstration | Starting point | Observable result |
| --- | --- | --- |
| Transform typed data | [Aggregation](../../../examples/language-design/data/aggregation.hml) | Exact summary; a wrong input type fails checking. |
| Validate input | [Validation](../../../examples/language-design/configuration/validation.hml) | Valid value and ordered errors for invalid fields. |
| Denied filesystem access | [CLI boundaries](../../../crates/hiko-cli/tests/project_boundary.rs) | Denial for the intended grant; no forbidden output file. |
| Bounded computation | [Work budget](../../../examples/limits/work_budget_demo.hml) | The same script stops under work-demo-tight and completes under work-demo-enough. |
| Resource stop | [Quota fixture](../../../examples/limits/should_fail_io_stdout.hml) | Exact boundary passes; one extra byte stops execution. |
| Simulated service | [Injected HTTP](../../../examples/http/http_client_test.hml) | Fixture result without network access. |
| Decision quality | [Paired cases](../../rnd/code-mode-benchmark.md) | Handwritten reference passes; a permitted wrong proposal fails the grader. |
| Reporting | [Existing replay](../../../benchmarks/report/README.md) | Check the input plan, compare two outputs and verify values per [#429](https://github.com/vectorian-rs/hiko/issues/429). No timing claim. |

Document the command, build features, policy and expected output for each.
Link existing tests rather than copying the grader or reporter. Use temporary
roots, bounded inputs and the narrowest existing suitable grants. No new runtime
features, live services, user files, benchmark measurements or shared pin edits.

~~~sh
cargo +1.99.1 test --locked --offline -p hiko-cli --test examples --test project_boundary
bun test benchmarks/report/replay.test.ts
~~~

Follow the reporter prerequisites and run any new test target explicitly.
Show one intentionally wrong expectation failing. Post a case-by-case result
and stable paths for R and Agent 3. Report uncovered cases rather than skipping them.
