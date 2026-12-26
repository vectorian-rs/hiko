# Thread per core and independent M:N schedulers

**Research proposal, not implemented.** Can we run independent Hiko jobs on
separate scheduler instances without changing how a script spawns, waits for
or cancels its children? Start with two jobs and two VM workers. Keep the
current runtime as the control. All performance and memory effects are
**unmeasured**.

## What runs today

Source baseline: `299243f`. The [runtime](../architecture/runtime.md) and
[VM](../architecture/vm.md) docs describe the current contract.

- The [CLI](../../crates/hiko-cli/src/run.rs) uses `ThreadedRuntime` when the
  configuration requires it. [`--workers`](../../crates/hiko-cli/src/args.rs)
  defaults to one. This is not automatic CPU placement.
- Inside one [threaded runtime](../../crates/hiko-vm/src/threaded.rs), M Hiko
  processes share N Rust `std::thread` VM workers. A process has its own VM
  state, not a dedicated OS thread. One worker owns a running process at a
  time; another can run its next slice. The [worker](../../crates/hiko-vm/src/threaded/worker.rs)
  calls `run_slice` with a reduction budget, not a wall-clock deadline. The
  default [scheduler](../../crates/hiko-vm/src/scheduler.rs) uses a shared FIFO
  of process IDs, a mutex and a condition variable, with 1,000 reductions per
  slice. It does not schedule guest processes as Rust futures.
- The caller of `run_to_completion` monitors completion and termination.
  The default [I/O backend](../../crates/hiko-vm/src/io_backend.rs) has an
  elastic blocking pool and a timer thread. Suspended processes can resume
  after completion. `ThreadedRuntime::new(1)` still has this machinery; it
  is **not** the [inline runtime](../../crates/hiko-vm/src/runtime.rs), where
  blocking I/O can stop other guest work on that thread.

## First experiment: change only the host layout

Proposed harness (not part of this PR): reuse the Rust runtime as is. A **group** is one existing
`ThreadedRuntime` with its own scheduler, process table and I/O backend. Give
it whole independent roots. Keep each root and all descendants in that group.

```text
A  one M:2 group                 B  two M:1 groups
   roots 0 and 1                    root 0           root 1
        |                              |                |
     shared FIFO                    local FIFO       local FIFO
       /     \                         |                |
   worker 0  worker 1               worker 0         worker 1
```

1. First run one root on `ThreadedRuntime::new(1)` as a correctness control.
   Use fixed, CPU-only child jobs that return checksums. Make each root emit
   one tagged result and compare it with a sequential reference.
2. In A, admit both roots with `spawn_root_vm` before calling
   `run_to_completion` once on `ThreadedRuntime::new(2)`. In B, create two
   one-worker runtimes and run their callers concurrently behind a start
   barrier. Join both callers. Do not run the groups serially.
3. Split the same 100 child jobs between roots 0 and 1 in both layouts:
   first 50/50, then 90/10. Finally give all 100 to root 0 and omit root 1.
   An idle group cannot help that tree. Report that case even if balanced
   workloads improve.

This tests partitioning, **not** CPU affinity. Count caller, timer and blocking
threads separately: equal VM worker counts do not imply equal thread counts.
Creating a second runtime also duplicates other runtime state, so this cannot
isolate the cost of the FIFO lock. No pinning, stealing, cross-group messages,
new dependencies, policy changes or public flags in the first experiment.

## From two workers to one worker per core

If the first comparison warrants it, hold the VM worker budget at C and vary
how many independent groups share it. For four eligible CPUs:

| Groups × workers | Placement of guest work |
|---|---|
| 1 × 4 | One M:4 scheduler; every worker can run any ready process. |
| 2 × 2 | Two independent M:2 schedulers; migration only inside a pair. |
| 4 × 1 | Four M:1 schedulers; each tree stays on one VM worker. |

These are alternatives, not nested thread pools. Let the host choose C from
its CPU allowance. Record physical cores, SMT siblings, CPU sets and container
quotas separately. An OS thread can move between CPUs. Test actual affinity
as a separate variable only where supported, and verify placement on the VM
workers, not just their callers. Otherwise label the run **unpinned**. Do not
infer a physical core count from Rust's
[`available_parallelism`](https://doc.rust-lang.org/std/thread/fn.available_parallelism.html).

## Correctness before timing

- Compare tagged results independent of completion order. Check each root's
  `failure(pid)` as well as the runtime result. Qualify IDs by group in the
  harness; never route a PID, child handle or I/O token into another runtime.
- Force one root to fail while the other completes. Check child cleanup,
  terminal cancellation, no late publication, no lost wakeups and shutdown
  with no stranded waiters. Use synchronized tests, not timing sleeps.
- Keep identical host policies and per-root limits. Hold aggregate admission,
  fuel, memory and I/O allowances fixed across layouts; do not grant each
  group a fresh copy of a shared allowance. If a limit cannot be preserved,
  stop that comparison. See [execution bounds](../architecture/execution-bounds.md).
- A single application tree spanning groups is a different design. It would
  need explicit ownership, wake routing, budget sharing and termination rules.
  Do not split a tree to make the benchmark scale.

## Evidence and follow-ups

Use the same release build, inputs, child count, reduction budget and host.
Keep compilation outside timing. Alternate A/B order over repeated trials;
report raw samples, completed jobs/s, per-root latency distributions, CPU time,
peak RSS and thread counts. Separate creation and teardown from execution where
observable; `run_to_completion` itself starts and joins workers. Record skew,
failures and timeouts. Do not report a tail percentile from two observations.

Investigate one change at a time, only if the measurements justify it:

| Question | Next comparison |
|---|---|
| Do idle workers coexist with a backlog? | Measure queue depth and idle time. Compare static placement with routing **new roots** first. Consider local queues and work stealing within one group separately; preserve single ownership and cancellation. |
| Does blocking I/O limit progress? | Keep the VM scheduler fixed. Compare the current backend with a readiness-based prototype using [Mio](https://docs.rs/mio/) or [Tokio](https://docs.rs/tokio/). Retain bounded workers for blocking operations. Test deadlines, cancellation, permit retention until work exits and discarded late results. |
| What does a suspended process cost? | Fix group count. Measure an empty runtime, then increasing counts of children parked at the same barrier with identical captures. Report RSS deltas, VM heap/stack usage and retained memory after reaping. Do not treat RSS per child as exact object size or include [join growth](../measurements/fiber-join-growth.md) in the parking measurement. |

Keep the shared FIFO if results are inconclusive, gains disappear under skew,
or isolation and accounting cannot be preserved. A positive result justifies
reviewing a separate experiment, not changing the default runtime.
