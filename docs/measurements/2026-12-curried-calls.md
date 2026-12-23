# Cost of saturated curried calls (2026-12)

**Measured and implemented.** A curried call that supplies every argument, `g d x`, cost
about twice a tupled call, `g (d, x)`, because it allocated a closure per missing argument.
Such calls now compile to one direct call, about 5× cheaper.

## How the calls ran before the change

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

## Change

A capture-free top-level `fun` of one clause and k ≥ 2 simple parameters gets a second,
k-argument entry compiled from the same body (`compile_curried_flat_fun`). It is recorded in
the flat-entry table used for tuple parameters, with shape `FlatShape::Curried`, so exports and imports carry
it. A call whose callee is that known global (the `direct_call_proto` guard) and which
supplies exactly k arguments becomes one `CallDirect` (`flat_call_target`). Partial calls
keep the nested closures. An over-saturated call uses the flat entry for its first k
arguments: `k 1 2 3` with `fun k a b = fn c => ...` calls the flat entry with `1 2`, then
the result with `3`.

- **Evaluation order.** Arguments still evaluate left to right; a test checks it with effects.
  Skipping the outer stages is unobservable apart from allocation, because they only build
  closures, so a heap-limit or fuel failure can occur at a slightly different point.
- **Cost.** The body of each such function is compiled twice, including any lambdas in it.

## Results

Same script and machine, release builds, median of 10, total seconds for 10M calls (the base
program does not change; per-call figures subtract about 1.83 s on the stack VM and 1.95 s on
the register VM):

| Variant | Stack before | Stack after | Register before | Register after |
|---|---|---|---|---|
| tup2 | 2.305 | 2.257 | 2.449 | 2.451 |
| cur2 | 2.906 | 2.015 | 3.184 | 2.173 |
| tup3 | 2.467 | 2.390 | 2.741 | 2.588 |
| cur3 | 3.436 | 2.104 | 3.676 | 2.276 |

A saturated curried call now costs about 19–33 ns over base instead of about 100–170 ns,
roughly 5× less, and less than a tupled call, whose flat entry still matches its tuple
pattern. The `benchmarks/` interpreter programs (ack, tak, nqueens, primes, ec_ack, ec_fib,
early_exit, global_builtin, list_length) are unchanged within ±3%: they use tupled functions.
So the gain is in code that calls curried functions in hot paths.

## Not covered

- Curried closures that capture variables, and `fun`s inside `let`, keep the nested closures.
- Multi-clause curried functions (`fun f 0 y = ... | f x y = ...`) keep the nested closures.
