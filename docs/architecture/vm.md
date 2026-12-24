# VM Structure and Process Creation

## Overview

The VM is split by responsibility:

- `crates/hiko-vm/src/vm/mod.rs`: `VM` state, constructors, public surface
- `crates/hiko-vm/src/vm/runtime_bridge.rs`: `RunResult`,
  `RuntimeRequest`, slice transitions, child VM creation
- `crates/hiko-vm/src/vm/dispatch.rs`: opcode interpreter, stack helpers, operand decoding
- `crates/hiko-vm/src/vm/builtins.rs`: builtin registration and builtin dispatch
- `crates/hiko-vm/src/vm/gc.rs`: allocation helpers and root-set calculation
- `crates/hiko-vm/src/vm/host.rs`: output sinks, stdin injection, authorized `exec` jobs
- `crates/hiko-std-native/src/`: Rust engines, including child/pipe execution. The VM owns
  dispatch, cancellation, budgets and conversion to Hiko values.

This keeps the runtime-facing contract narrow while keeping execution-local
state inside `VM`.

Operational assumption: Hiko VMs are typically short-lived and run for seconds
to minutes. That makes correctness, isolation, and clear teardown the primary
optimization targets; long-horizon concerns such as heap compaction,
cache-pruning, or daemon-runtime tuning are secondary unless the embedding
model changes.

## Stack verification at load

Before execution the [bytecode verifier](../verification/verification.md#bytecode-verifier)
checks the minimum reachable stack depth at each instruction. Paths may join
at different depths if every path supplies enough values. A reachable loop
that can lose stack depth on every lap is invalid, even if its first lap is
safe. The verifier may report the cycle directly rather than the eventual
underflow. For multiple faults, the first diagnostic depends on traversal
order; it identifies the chunk, instruction offset and cause of the stack error.
This does not change register translation's stricter equal-depth requirement.

## State Ownership

Execution-local state is owned by `VM`:

- cancellation (`VM::request_cancellation`)
- slice fuel, and the process tree's shared fuel budget
- stack and call frames
- per-process heap and string cache

`Process` owns lifecycle metadata that the runtimes need:

- `pid`
- `status`
- `parent`
- `children`: children whose result the process has not consumed yet
- scope membership

The runtime should treat `RunResult` as the only public execution transition.
It can request cancellation or resume blocked work, but it should not mutate VM
internals directly.

## Top-level bindings

An exported function in a top-level `local` block captures the private values
it uses before that block ends. Mutually recursive exports keep their lexical
bindings and call captured functions through their closure environments.
Captured values remain GC roots and use the normal spawn sendability checks.
Capture-free functions retain direct calls, tuple flattening and their existing
work accounting. A capture-free curried `fun` with one clause and 2–255 simple
parameters also gets an entry taking all its arguments, so a call that supplies
every argument skips the intermediate closures. This uses the ordinary closure
representation. A top-level `val x = f` of such a function keeps `f`'s direct
and flat entries.

Rebinding a top-level name creates a new lexical identity. Functions and
closures keep the identities they resolved when compiled, including after
multiple rebindings, imports, and child-process snapshots.

The compiler assigns identities with a per-name counter. A binding read by a
compiled function or closure keeps its global slot. An unread binding, or one
read only by earlier main-chunk code, can give its slot to the next binding of
the same name. This avoids retaining unread historical values and consuming a
new global slot for every rebind. Identity suffixes can therefore have gaps in
the program's global-name table; `VM::get_global` returns the latest defined one.

## Execution Boundaries

Use `VM::run()` for one-shot execution. Without a fuel limit, a bytecode loop
can keep control indefinitely. Use `VM::run_slice(reductions)` for scheduling.
It limits opcode dispatch, not time inside a builtin, host call or collection.
See [execution bounds](execution-bounds.md) for cancellation and budget rules.

## Runtime/VM Transition Contract

The steady-state flow is:

1. A runtime dequeues a runnable process.
2. It temporarily owns the `Process` and calls `VM::run_slice(reductions)`.
3. `run_slice` interprets bytecode until one of four boundaries:
   - normal completion
   - failure
   - reduction budget exhaustion
   - a runtime request emitted by a builtin
4. The runtime maps `RunResult` back into process-table state:
   - `Done` / `Failed` / `Cancelled`: terminal
   - `Yielded`: runnable again
   - `Spawn`: create child VM/process, then resume parent
   - `Await` / `AwaitResult` / `WaitAny`: blocked on child state
   - `Io`: blocked on the I/O backend

The threaded runtime has one extra state transition: while a process is running,
it is removed from `processes` and exists only on the worker thread stack.
`live`, `waiters`, `any_waiters`, `io_waiters`, `pending_cancels`, and
`tombstones` are the runtime-side structures that preserve visibility across
that gap. Any party that changes a process's state first takes it out of
`processes`; see [`runtime.md`](runtime.md#process-lifecycle) for the
terminal transition and the wake protocol.

## Process Creation Path

Creating a child process currently means:

1. `runtime_ops::create_child_vm_from_parent`
2. `VM::create_child`
3. deserialize spawn captures into the child heap
4. `VM::setup_closure_call`
5. wrap in `Process`
6. insert into the runtime-specific process table

The runtime owns table insertion. The VM does not schedule children.

### Current cost model

`VM::create_child`:

- reuses compiled bytecode/functions through `Arc`
- shares the parent's builtin table (`Arc<BuiltinTable>`); the child's global
  table starts empty and caches a builtin or inherited global on first use
- shares the parent's filesystem policy and its opened directory capabilities
  (`Arc<FsPolicy>`), so no directory is reopened at spawn
- clones the remaining capability configuration (exec/http)
- reuses already-resolved `exec` allowlist paths instead of re-walking `PATH`

`create_child_vm_from_parent`:

- allocates the temporary `Vec<Value>` used for deserialized captures
- allocates child heap objects for any captured strings/tuples/data
- installs one initial `CallFrame`
- allocates one `Arc<[Value]>` for the closure capture slice

## Measuring Cost

Run `cargo run -p hiko-vm --example process_creation_cost --release` after
changes to child creation. Keep the fixture in sync. Compare bare VM creation
with the spawn cases to include capture handling. The [process creation results](../measurements/performance.md#process-creation)
exclude scheduling and process-table insertion.
