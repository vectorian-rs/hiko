# Cost of saturated curried calls (2026-12)

**Measurement and proposal, not implemented.** A curried call that supplies every argument,
`g d x`, costs about twice a tupled call, `g (d, x)`, because it allocates a closure per
missing argument. Compiling such calls as one direct call would remove that cost.

## How the calls run today

- `fun g d x = body` compiles to nested one-argument functions
  ([`compile_curried_fn`](../../crates/hiko-compile/src/compiler.rs)). `g d x` calls `g` with
  `d`, which allocates a closure holding `d` and returns it; calling that closure with `x`
  runs the body. A call with k arguments makes k calls and k - 1 closure allocations.
- `fun g (d, x) = body` also gets a flat entry point that takes the tuple components as
  separate arguments. A call whose tuple is written out at the call site, `g (d, x)`, calls
  it directly without building the tuple (`direct_flat_proto`). One call, no allocation.

## Measurement

[`scripts/curry-bench.ts`](../../scripts/curry-bench.ts) generates one program per call shape.
Each runs the same body (`case o of None => d | Some x => x`) 10,000,000 times; only the call
differs. It times them with hyperfine under the `benchmark` policy and subtracts the `base`
program (same loop, body inlined) to get the cost per call.

Source 21816e9, release build, Apple M1 Max, median of 10 runs:

| Variant | Call | Stack VM (ns/call) | Register VM (ns/call) |
|---|---|---|---|
| one | `g x` | 24 | 27 |
| part | `h x`, `h = g 0` built once | 23 | 27 |
| tup2 | `g (d, x)` | 45 | 50 |
| cur2 | `g d x` | 102 | 103 |
| tup3 | `g (a, d, x)` | 59 | 69 |
| cur3 | `g a d x` | 198 | 174 |

The one-argument and tupled variants repeat within about 5–15 ns. The curried variants vary more
(cur2 ±16–35 ns, cur3 range 160–310 ns), consistent with being allocation-heavy. The register
VM column uses a build with `--all-features`; the stack column omits `register-vm`. Absolute
numbers vary with machine and heap settings; compare ratios, not nanoseconds.

Reproduce with `bun scripts/curry-bench.ts` (`RUNS`, `HIKO_BIN`). Like `bench.ts`, it needs a
populated module cache.

## Findings

1. Currying more than doubles a call: cur2 costs about 2.1–2.3× tup2 and cur3 2.5–3.4× tup3.
   Each extra curried argument adds about 70–100 ns; each extra tuple component 14–19 ns.
2. The cost is the closure allocation, not the call. `part` calls a closure without
   allocating one and costs the same as a direct one-argument call.
3. Both VMs show the same pattern.

## Proposed change

Give each capture-free top-level curried `fun` of k parameters a second, k-argument entry
point with the same body, like the flat tuple entry. At a call site whose callee is that
known global (the existing `direct_call_proto` guard) and which supplies exactly k arguments,
emit one `CallDirect` to it. Partial applications keep the nested closures.

Expected result: cur2 near tup2, cur3 near tup3. Preserve:

- **Evaluation order.** Arguments are still evaluated left to right. Skipping the outer stages
  is unobservable apart from allocation, because a curried `fun`'s outer stages only build
  closures. A heap-limit or fuel failure can therefore occur at a slightly different point.
- **Fuel and growth tests.** Saturated calls execute fewer instructions, so exact fuel
  thresholds in tests move.
- **Both VMs and imports.** Register translation must handle the new entry, and
  `CodegenInterface` must export it next to `flat_protos` so calls across modules use it.

## Open before a plan

- Measure the existing `benchmarks/` suite to see how often real code makes saturated curried
  calls in hot loops. Std's own inner loops are tupled; most per-element callbacks take one
  argument, so the gain is mainly in user code calling curried helpers per element.
- Decide whether curried closures that capture variables (not top level) are in scope.
