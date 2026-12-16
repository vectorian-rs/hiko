# Performance audit

Use the [audit report format](index.md#audit-reports). Start with one falsifiable
claim about a named workload. Choose the metric before measuring: emitted calls,
VM work, heap allocations, elapsed time or throughput. Do not substitute one
for another.

1. Record baseline and candidate commits, toolchain, build profile, features,
   allocator, platform, worker count, policy, fixture and input sizes. Verify
   equal results and equivalent work before comparing timings. Change one
   variable at a time.
2. Follow [call paths](../architecture/call-paths.md). Use
   `hiko disasm --calls <file.hml>` for emitted call sites, not execution counts.
   For a deterministic single-VM fixture defining `setup` and `probe`, run
   `hiko probe --config hiko.toml --policy benchmark --sizes 64,128,256 <file.hml>`.
   Report unavailable allocation metrics as `n/a`. Do not use this probe for spawn.
3. For elapsed time or threaded work, use the [benchmark procedure](../architecture/performance.md)
   on both revisions under matching conditions. Report repeated runs, variation
   and warm-up policy. Separate startup from steady state where it matters.
4. Compare absolute values, deltas and growth at n, 2n and 4n. Investigate
   noise and outliers before declaring a regression. Check that a speedup did
   not skip validation, weaken a limit or change observable results.

Include the commands and relevant output for each claim. State what the
measurements support, what remains unmeasured and the smallest follow-up
experiment. Do not extrapolate a microbenchmark to the entire VM.
