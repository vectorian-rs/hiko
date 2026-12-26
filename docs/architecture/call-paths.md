# Call Paths and Per-Call Cost

How a call compiles and what it costs, measured with two tools rather than read
from the compiler.

## Tools

```bash
hiko disasm [--config hiko.toml --policy <name>] <file.hml>   # ops; not a stable format
hiko disasm --calls [--function <name>] <file.hml>
hiko probe --config hiko.toml --policy benchmark [--sizes 0,10,100,1000] <file.hml>
```

`disasm --calls` prints one `call` line per call site and one `build` line per
function that builds heap values:

- `path` is `direct` (`CallDirect`, one argument), `direct-flat` (`CallDirect`
  to a flat entry: each argument in its own slot, no tuple, no intermediate
  closures), `self` (`CallSelf`, a local function calling itself) or `closure`
  (`Call` through a closure value).
- `tuple_arg=yes` means the single argument is a tuple built just before the
  call on every path. `no` means only that this is not certain, as when each
  branch builds its own tuple; `probe` counts the allocations.
- A top-level function's wrapper and flat entry share a name; `fn_arity` tells
  them apart. A function created by another is named under it, as
  `List.length/loop` or `count/<lambda>`. `--function count` selects `count`
  with the functions it creates; `--function List.` selects a module.
- `at` is `line:col` in the entry file; `-` when the compiler generated the
  call without a span, such as a wrapper forwarding to its flat entry; or
  `unmapped` when the entry file imports modules, because imported modules
  share the entry file's span file id.
- `build` counts are static: how often each op runs depends on the program.

`probe` takes a file that defines `setup : Int -> a` and `probe : a -> b`.
For each size `n` it runs `setup n` alone and then `probe (setup n)` and prints
the difference:

- `work`: executed VM instructions plus GC charges. The register VM charges
  the stack instructions each of its instructions replaces, so work is the
  same on both VMs.
- `allocs`: GC objects allocated, in builds with `--features heap-metrics`;
  `n/a` otherwise.
- `growth a..b`: the change per element between consecutive sizes.

`setup` must be deterministic, since its cost is measured twice and
subtracted. A collection during `probe` also traces the data `setup` built,
so GC charges in `work` can grow with that data. Both numbers are then
deterministic: machine load does not change them. Use hyperfine (see
[performance.md](performance.md)) for wall-clock time. Probe runs one VM
without the process runtime, so a probe that spawns fails.

## One prepared call (S1)

From the repository root, use a release CLI and the frozen, import-free
[local_tuple](../../tests/calls/local_tuple.hml) client. This is not a general
script runner. No project, provider, policy file or Hiko clock grant is used.

```sh
cargo +1.99.1 build --release --locked -p hiko-cli --target-dir target/time
cargo +1.99.1 build --release --locked -p hiko-cli --features heap-metrics --target-dir target/count
target/time/release/hiko-cli bench plan.json slot.json tests/calls/local_tuple.hml
```

The trusted launcher supplies two closed JSON objects (UTF-8, unique keys,
no trailing data, at most 1 MiB each). For example, plan.json:

```json
{"experiment":"e1","sizes":[0,10,100,1000],"warmups":2,"repeats":3}
```

slot.json has the following shape (substitute real identities; the launcher
creates a fresh nonce per invocation):

```json
{"mode":"time","attempt":1,"pair":1,"side":"A","order":"AB","nonce":"e1-1-A-time","runner_hash":"H","host_id":"host1","build":{"revision":"REV","binary_hash":"H","rustc":"1.99.1","target":"aarch64-apple-darwin","profile":"release","vm":"stack","features_hash":"H","flags_hash":"H","lock_hash":"H"}}
```

For counters use mode `counters`, explicit null pair and order, and the
metrics binary and feature hashes. The same plan selects sizes; the counter
protocol always has zero warmups and one repeat. For both builds add
`register-vm` to measure the register-enabled configuration and set vm to
`register-enabled` (not a claim that every function translated). Side A/B,
order AB/BA, attempt and timing pair start at 1. Sizes are strictly increasing
(1–32 entries, 0–1,000,000), warmups 0–10, repeats 1–101. One iteration;
including a preflight per size, at most 4,096 fresh VMs per invocation.
All numbers are nonnegative integers ≤ 2^53−1. Use printable ASCII identifiers
without spaces, 1–128 bytes. Revision is 40 lowercase hex digits. Each H is
`blake3:` plus 64 lowercase hex digits.

The runner checks the executable digest, fixed fixture bytes, release-style
build (debug assertions off), linked CLI and VM register/heap-metrics flags
and absence of opcode-stats. The launcher must attest the actual release
profile, revision, compiler, target, flags, Cargo.lock, effective CLI + VM
feature manifest, runner source and host. Supplied identities are not proof.
Plan, fixture and built-in bench-pure policy hashes cover exact bytes. Inputs
hash the compact JSON size array; the oracle hashes the same bytes because
expected(n) = n. Seed 0 means no randomness.

One compilation per size. Each execution runs setup, collects with normal
roots, stages a Unit → Int closure, then measures its body through return and
fuel settlement. Observation, preflight, warmups and rendering are outside
elapsed samples. Setup shares finite work, host and heap limits with the call.
Every answer must equal n. Counter builds take no timestamps: VM fuel, host
charges and successful GC object allocations are deltas; entry, phase peak
and lifetime peak are absolute estimated retained bytes, not allocation bytes
or RSS. Zero is observed; null means unavailable by mode.

Exit 0 writes one complete [S1 document](https://github.com/vectorian-rs/hiko/issues/397#issuecomment-7887837289)
(≤1 MiB, positive ns/batch for timing). Exit 2 means usage/configuration,
1 execution/check failure; stderr starts with a reason code. Capture stdout
to a temporary file and publish only after exit 0 and complete validation;
interruption or write failure can leave partial bytes. A file is not a verdict.

## Patterns

Generated by `bun scripts/call-paths.ts` from [`tests/calls`](../../tests/calls).
The `hiko-cli` test `call_paths` checks each `<name>.calls` against
`disasm --calls` and each `<name>.probe` against `probe`, allocations only in
`heap-metrics` builds; `bun test scripts` checks this table against the
corpus. To change it, edit or add a corpus file, then run
`HIKO_BLESS=1 cargo test -p hiko-cli --features heap-metrics --test call_paths`
and `bun scripts/call-paths.ts`.

<!-- call-paths:start -->
| Pattern | Call sites | Static builds | Allocations per element |
|---|---|---|---|
| [Saturated call through a top-level val alias](../../tests/calls/alias.hml) | `sum` calls `add` (direct-flat)<br>`sum` calls `sum` (direct-flat) | `add`: MakeClosure=1 | 0.00 |
| [Call to a function passed as an argument](../../tests/calls/higher_order.hml) | `apply_n` calls a closure<br>`apply_n` calls `apply_n` (direct-flat) | `probe`: MakeClosure=1 | 0.00 |
| [Local loop with curried arguments](../../tests/calls/local_curried.hml) | `probe/loop/<lambda>` calls a closure<br>`probe/loop/<lambda>` calls a closure | `probe`: MakeRecClosures=1<br>`probe/loop`: MakeClosure=1 | 1.00 |
| [Local loop with a tuple argument](../../tests/calls/local_tuple.hml) | `probe/loop` calls `probe/loop` (self) with a tuple | `probe`: MakeClosure=1, MakeTuple=1<br>`probe/loop`: MakeTuple=1 | 1.00 |
| [Call to a partially applied function](../../tests/calls/partial.hml) | `sum` calls a closure<br>`sum` calls `sum` (direct-flat) | `add`: MakeClosure=1 | 0.00 |
| [Top-level self-recursion with curried arguments](../../tests/calls/top_curried.hml) | `count` calls `count` (direct-flat)<br>`count/<lambda>` calls `count` (direct-flat) | `count`: MakeClosure=1 | 0.00 |
| [Top-level self-recursion with a tuple argument](../../tests/calls/top_tuple.hml) | `count` calls `count` (direct-flat) | none | 0.00 |
<!-- call-paths:end -->

A local function never gets a flat entry, so a local loop allocates its tuple,
or the closure from its first curried argument, on every step.
