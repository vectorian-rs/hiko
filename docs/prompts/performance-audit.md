# Performance audit

Use the [audit report format](index.md#audit-reports). Start with one falsifiable
claim about a named workload. Choose the metric before measuring: emitted calls,
VM work, heap allocations, elapsed time or throughput. Do not substitute one
for another.

1. Record baseline and candidate commits, toolchain, build profile, features,
   allocator, platform, worker count, policy, fixture and input sizes. Verify
   equal results and equivalent work before comparing timings. Change one
   variable at a time.
2. Choose only the [tools](../architecture/call-paths.md#tools) that answer the
   question. Use `hiko disasm --calls` for emitted sites, not execution counts.
   Use `hiko probe` for deterministic single-VM work, not spawn workloads. Report
   unavailable allocation metrics as `n/a`.
3. For elapsed time or threaded work, time the named fixture on both revisions
   under matching conditions. Report repeated runs, variation and warm-up policy.
   Use the [benchmark suite](../architecture/performance.md) for broader comparisons.
4. Compare absolute values and deltas. For growth claims, measure at n, 2n and
   4n (for example 64, 128 and 256). Investigate
   noise and outliers before declaring a regression. Check that a speedup did
   not skip validation, weaken a limit or change observable results.

Include the commands and relevant output for each claim. State what the
measurements support, what remains unmeasured and the smallest follow-up
experiment. Do not extrapolate a microbenchmark to the entire VM.
