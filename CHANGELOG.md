# Changelog

## Unreleased

### Breaking: descriptive Std type names (#312)

Replace `Int32.T`, `Word32.T`, `Float32.T`, `Random.T`, `Fiber.T(a)` and
`Dict.T(a)` with `Int32.Int32`, `Word32.Word32`, `Float32.Float32`,
`Random.Generator`, `Fiber.Fiber(a)` and `Dict.Dict(a)` respectively.
For selective imports, replace `type T` with the new name, for example
`import Std.Random (type Generator)`. Replace `Bytes.T` with built-in
`Bytes` and remove its type selector. Inferred calls need no edits;
`Int32.of_int` and `Word32.of_word` still return `Result`.

### Standard library domains and collections (#316)

- Breaking: List, String and Bytes lengths, Dict.size and Health.count return
  Natural. List.nth, take and drop take Natural. Use Natural.of_int for dynamic
  counts. Take and drop return lists directly; remove matches on List.InvalidCount.
- Add Std.Set for immutable sets of strings with ordered enumeration.
- Breaking: use Natural for slice coordinates, JSON indices and lengths,
  formatting widths, byte offsets and duration magnitudes. Time.from_ms is
  direct; Time.from_s still reports overflow. Signed instants are unchanged.
- Random.int_between takes a Positive exclusive bound. Random.bytes and
  Random.int_between now return the value and next state directly. Entropy
  remains fallible. Recompile callers against the new native error layouts.
- Breaking: Github.Issue uses Std.Result and ordered Action values, not JSON
  update specifications. Update errors include the acknowledged action count.
  AWS listings expose typed errors and optional fields. Sre.Health.Check now
  takes an optional timestamp, and CloudWatchAlarms preserves the AWS cause.
  Pin Std for both providers. Rust async extension jobs now take a JobContext.
- Document how to choose between signed integers, counts and positive bounds,
  including where to validate dynamic input. See the [numeric policy](docs/language/numerics.md#standard-library-domain-policy).

### Breaking: local algebraic effects removed (#383)

- Replace handlers with explicit functions and results. Call `Std.Filesystem` directly
  and pass a logger or sink instead of emitting `LogEvent`. See the [migration guide](docs/language/effects.md).
- VM-managed I/O, fibers and capability checks remain.

### Integer subranges (#315)

- Add nullary aliases such as `type Octet = Int range 0 .. 255` and two-arm
  range cases. The formatter and editor grammar recognize both forms.
- `Positive` and `Natural` are predefined ranges of `Int`. Literals are checked at
  known targets, scalar ranges widen by containment, and arithmetic returns
  `Int`. Use `Std.Natural` and `Std.Positive` for checked conversions and helpers.
- Breaking: rename conflicting type declarations and lowercase type variables
  `natural` or `positive`. Value names are unaffected.

### Breaking source change (#310)

Projects and extensions can no longer import `__Builtin` modules. Use `Std.*`
(e.g. `Std.Int32` for checked integers), `Hash.Blake3` or `Http.Client` and
declare the package dependency. Runtime capability grants are unchanged.

### Typed library outcomes (#280)

- **Breaking:** use `import Std.Result (Ok, Err)` and match the result of
  fallible Std, Http.Client and Sre.Report calls. The compiler checks native
  constructor order and payload types against the owning module. Policy denials,
  runtime limits, cancellation, deadlines and internal failures still stop execution.
- Numeric conversions, exact string and byte ranges, regexes, formatting,
  randomness, dates and durations report specific errors. `Bytes.get` returns
  an option. JSON queries take a parsed value and distinguish missing paths
  from JSON null. A reader error closes the reader and its aliases.
- Environment lookup and line input distinguish absence or EOF from empty
  text. A missing file is `Err (Filesystem.Io Filesystem.NotFound)`; invalid
  text reports the byte offset. Exec distinguishes exits from signals, and
  Fiber distinguishes invalid input from a child failure. Log and Report
  propagate output failures; an emitted prefix is not rolled back.
- HTTP responses include non-2xx statuses and byte-valued headers. Use
  `Client.header_bytes` for ordered matches or `Client.header_text` for strict
  UTF-8 decoding. See [handling errors](docs/language/error-handling.md).

### Typed HTTP Decode Results (#311)

- **Breaking source change**: `Http.Client.request_json` and `request_msgpack`
  return the canonical JSON body type, not a caller-chosen type. With
  `builtin-json` enabled, import `Std.Json` to inspect the body as `Json.Json`.
  HTTP-only builds can carry the body without inspecting it. Direct and
  threaded execution return the same JSON constructors.
- **Breaking extension change**: an extension signature is rejected when a
  type variable in its result does not come from argument data. Extensions
  can forward a typed PID unchanged, but cannot obtain its result by
  awaiting it or use a callback to supply a result.

### Canonical Type Syntax (#305)

- **Breaking source change**: write `Int`, `List(a)`, `Result(a, e)`, and
  `M.Box(a)`. Type variables are lowercase without a tick. Type applications
  and declaration parameters use parentheses. Products `a * b` and
  right-associative function types `a -> b -> c` keep their meaning.
- **Selective type imports**: `import Std.Result (type Result, Ok)` lets you
  write `val answer : Result(Int, String) = Ok 42`. Type selection does not
  import constructors or change module initialization. Migrate source and
  dependency pins together when upgrading.

### String Templates (#285)

- **`$"..."`**: `$"{staging}/hour={hh}"` means `staging ^ "/hour=" ^ hh`.
  A hole holds one lowercase value name of type `string`; `{{` and `}}` are
  literal braces, and escapes are always text. It lowers to a balanced `^`
  tree; no VM change.
- **Primitive type names in structures**: `type string = ...` inside a
  structure is now rejected, as at top level.

### Strict UTF-8 at Std Boundaries (#294)

- **No replacement text**: `Bytes.to_string`, `Env.get`, `list_dir`,
  `walk_dir` and the paths `glob` returns fail with a runtime error naming the
  builtin when data is not valid UTF-8, instead of returning replacement
  characters.
- **`String.byte_length`**: the UTF-8 byte count in O(1). Every policy that
  grants `capabilities.string.length` also grants `string.byte_length`.

### Closed Records and Dot Access (#286)

- **Records**: `{name = e, ...}` literals, `{name = p, ...}` patterns and
  `{name : t, ...}` types, with exact shapes and fields in any order. `{}` is
  a record, not unit. Records compile to the existing product ops.
- **Projection**: `r.name` binds tighter than application, so `f x.name` is
  `f (x.name)`. `M.value.field` projects from a qualified value. A receiver
  whose shape is not known needs a record annotation.
- **Tools**: the formatter keeps field order and comments inside records;
  Tree-sitter and its highlights cover the new forms.

### Call-Path and Cost Tools (#292)

- **`hiko disasm`** prints each function's bytecode; `--calls` prints one line
  per call site (direct, direct-flat, self or closure, and whether the
  argument is a tuple) and the heap-building ops per function (#289).
- **`hiko probe`** measures one call per input size: VM work and, with
  `--features heap-metrics`, GC allocations, plus their growth per element.
- **Call-path corpus**: `tests/calls` pins the call path, VM work and
  allocations of common call patterns; `docs/measurements/call-paths.md` is
  generated from it.
- **Call spans**: a call op carries the call expression's span, not its last
  argument's. Runtime errors at a call, or at a following op without its own
  span (`div` in `10 div f 3`), point at the call (`f 3`).

### Direct Curried Calls (#283)

- **Saturated curried calls**: a call supplying every argument of a
  capture-free, single-clause top-level curried `fun` is one direct call, with
  no intermediate closures. An over-saturated call is a direct call followed
  by a closure call; partial calls are unchanged.
- **Aliases**: a top-level `val x = f`, and a structure's public name under
  `:>`, keep `f`'s direct and flat entries, so `Option.get_or` and
  `Option.map_option` call as fast as their targets.
- **`List.nth` and `List.drop`** recurse without allocating per element.

### Composable Std List, Option and Result Outcomes (#279)

- **Absence returns `Option`**: `List.nth index xs` (index first),
  `List.last` and `List.find` return `Option` instead of panicking.
- **Option fallbacks**: `Option.get_or default opt` takes the default first,
  like `with_default`. New `Option.or_else` and `Option.unwrap_or_else` call
  their fallback only on `None`.
- **Unit taps**: `Result.tee` and `Result.tee_err` accept only
  `unit`-returning callbacks.
- Matching these values needs `import Std.Option` or `import Std.Result`
  next to `import Std.List`.

### Public Import, Builtin and Policy-Key Cutover (#186)

- **`use` removed**: local file inclusion is gone; `use` stays a reserved word
  whose parse reports `use was removed; use import Proj.<Module> for local
  modules under src/`. Local composition is `import Proj.<Module>` resolving
  under the owning project's `src/`, with exact-spelling, symlink-refusing
  resolution and entry-cycle detection.
- **Nested, top-only imports**: import names take two or more upper-case
  segments (`Acme.Net.Client`, lock key `"Net.Client"`, nested `modules/`
  layout and cache URLs). Imports are top-level and must come before the
  first declaration.
- **Module-only builtins**: ordinary source can no longer name bare builtin
  aliases (`println`, `spawn`, `int_to_string`, …). Each names its
  replacement: `builtin `X` is internal; import Std.Y and use Y.z`. Compiler-owned
  `__Builtin` modules remain internal; their
  members dropped their `_raw` suffixes; `BuiltinProcess` is `BuiltinFiber`.
  Structure `val` members now follow the language's non-recursive `val`
  rule, so a member may alias the outer name it replaces.
- **Policy keys follow the builtin map**: `capabilities.convert.*` and
  `capabilities.math.*` became `int`/`float`/`char`/`word` keys named after
  the module functions; `capabilities.process.*` folded into
  `capabilities.fiber.*`, with the shared `await_process` leaf split into
  `fiber.join_or_fail` and `fiber.join` and `fiber_await_all`'s key now
  `capabilities.fiber.join_all`; `http` and `hash` keys nest
  (`http.client.*`, `hash.blake3.*`); `exec`'s leaf is `run`. Old keys fail
  to parse with an explicit rename hint. The dead `capabilities.date`
  family was removed outright: date builtins are runtime aliases that were
  always registered, so its leaves never changed behavior.
- **Thin math wrappers**: `Std.Float.abs/sqrt/floor/ceil` and `Std.Int.abs`
  now exist, completing the audit map for the formerly bare math builtins.
- Repository programs, policies, fixtures, library sources, generated docs
  and lock hashes migrated together from one inventory.

## 0.8.0

### Cloud Provider Integration

- **AWS host handles**: added opaque `Aws.Config`, `Aws.S3.Client`, and `Aws.SQS.Client` host resource handles with capability-gated construction and automatic cleanup on garbage collection.
- **GitHub integration**: added a policy-gated GitHub client library (`Gh`) for creating, reading, updating, and closing issues directly from Hiko scripts.

### Module System

- **Selective named imports**: added syntax for importing specific values from modules: `use "module" { foo, bar }` for cleaner namespaces and reduced namespace pollution.
- **Lockfile verification**: added `hiko-cli lock verify` command to verify integrity hashes of locked dependencies against the lockfile.
- **Remote module policy hardening**: remote module fetching now validates policy constraints before download and compiles verified modules directly from memory.

### Performance

- **Compact bytecode opcodes**: added `GetLocal0`–`GetLocal3`, `SetLocal0`–`SetLocal3`, and `GetField0`–`GetField1` opcodes for 1-byte encoding of common local and field accesses, reducing bytecode size by 30–50% for ML patterns.
- **Filesystem capability hardening**: filesystem operations now use `cap_std` for capability-bounded directory access, ensuring paths stay within declared sandbox boundaries.
- **Builtin accounting**: string, JSON, regex, and split operations now properly account for intermediate allocations to prevent unbounded memory growth.

### Verification and Documentation

- **Verification status snapshot**: added comprehensive verification documentation covering bytecode, type safety, effect handler, and TLA model checking guarantees.
- **Documentation reorganization**: split architecture docs into runtime, VM, host handles, and structured concurrency; created language deltas reference; added TLA specification scripts.
- **Rust memory layout docs**: documented VM value representation tradeoffs between 16-byte copy values vs tagged references.

### Runtime Hardening

- **Threaded runtime invariant checks**: added runtime invariant checks in threaded execution mode to catch scheduler corruption.
- **Race condition fixes**: fixed lost-wakeup races in threaded await and wait_any paths; added deduplication of pids in wake operations.
- **Process tombstone cleanup**: child processes now leave tombstones for immediate heap freeing without waiting for join.
- **Runtime cancellation**: added structured cancellation primitives with cooperative fiber termination.

### Tooling

- **CLI formatting**: added `hiko fmt` with recursive support and tree-sitter CST backend.
- **Harness tooling**: added Hashline support for agentic coding workflows and programmatic harness configuration.


## 0.7.0

### Language and Surface Syntax

- **Pipeline operator**: added a left-associative `|>` operator that desugars to ordinary application, so `x |> f |> g` reads as `g (f x)` while keeping the core language free of new runtime machinery.
- **Timezone-aware date/time stdlib**: added `Std.Time` and `Std.Date` with Jiff-backed timezone handling, RFC3339 formatting/parsing, fixed-offset zones, and IANA zone lookup behind the `builtin-time` feature.
- **Width-specific numeric modules**: added opaque `Int32`, `Word32`, and `Float32` stdlib modules backed by Rust builtins over the existing `int`, `word`, and `float` VM representations.

### Correctness and Diagnostics

- **Polymorphic inference fix**: repaired scheme instantiation so polymorphic builtins such as `panic` no longer leak concrete instantiations across call sites or modules.
- **Opaque export inference fix**: type inference now processes abstract types and exported values emitted by opaque module ascription, fixing a latent compiler issue independent of the numeric module work.
- **Checked conversion hardening**: `word_to_int`, `int_to_word`, and `int_to_char` now reject out-of-range inputs with checked conversions instead of silently casting or wrapping.
- **Layered runtime diagnostics**: CLI `run`/`check` now make config/runtime selection explicit and report missing builtin/capability failures at the layer that rejected them.
- **Iterative structural equality**: `values_equal` now uses an explicit worklist instead of recursive descent, preventing host stack overflow on deeply nested equalities.

### VM Hardening

- **Verified effect stack behavior**: the bytecode verifier now enforces stack effects for effect-handler opcodes instead of skipping chunks that contain them.
- **Checked continuation restore paths**: continuation/frame restoration now uses checked arithmetic and additional bounds checks in control-flow-sensitive runtime paths.
- **Heap limit errors**: heap object-limit exhaustion now reports a runtime error instead of panicking the host process.
- **Handler depth cap**: installed effect handlers are bounded to prevent untrusted code from growing handler stacks without limit.

### Tooling and Ecosystem

- **Tree-sitter pipeline support**: the `tree-sitter-hiko` grammar, generated artifacts, and corpus tests now understand `|>` so editor tooling matches the handwritten frontend.
- **Documentation refresh**: updated the README, system description, bootstrap EBNF, and examples to reflect `|>` and the new time/date surface.

## 0.6.0

### Language and Surface Syntax

- **Lowercase builtin type names**: source-level builtin types now use lowercase spellings such as `int`, `float`, `bool`, `string`, `char`, `unit`, `bytes`, `rng`, and `pid`. Uppercase aliases like `Int` are rejected with a migration error.
- **SML-style source cleanup**: stdlib modules, examples, tests, and builtin reference docs now consistently use lowercase builtin type names in source snippets and signatures.

### Runtime and Process Execution

- **Lighter child processes**: spawned VMs now share immutable compiled program/code data instead of cloning bytecode, constants, and effect metadata per child.
- **Cheaper process startup**: new VMs start with a much smaller default stack and no eager 4096-slot heap reservation, reducing per-process overhead.
- **Runtime-backed local runner**: `hiko-vm-hiko-run-all-policy` now executes scripts through `Runtime`, so runtime-managed examples such as `spawn_stress.hml` are exercised by `tools/run_all.hml`.
- **Root failure reporting**: the local runtime runner now exits nonzero when the root process ends in `Failed(...)` instead of silently succeeding.
- **Documented VM stack/frame guards**: the fixed value-stack and call-frame limits are now exposed as public constants and documented alongside heap and fuel limits.
- **Boundary-triggered local GC**: long-lived processes now opportunistically collect at suspension boundaries after moderate allocation bursts, reclaiming request-local garbage sooner without introducing any global collector.
- **Typed process handles**: `spawn` now returns `pid` instead of `int`, and process operations use first-class `pid` values instead of raw integers.
- **Removed mailbox messaging**: deleted the old `send_message` / `receive_message` mailbox path so the runtime matches the current `spawn` / `await_process` process model.

## 0.5.1

### Runtime and Tooling

- **Streaming output**: `print` and `println` now write to a runtime output sink immediately in `hiko-cli` and generated policy VMs instead of buffering until process exit.
- **Opt-in output capture**: VM output buffering is now disabled by default to avoid unbounded memory growth in long-running services, while runtime helpers and the harness enable capture explicitly when they need it.
- **Generated VM support**: policy-generated binaries now install the streaming stdout sink by default so tools like `tools/run_all.hml` emit progress incrementally.

## 0.5.0

### Runtime and Concurrency

- **Process runtime**: added `run_slice`, `Runtime`, `ThreadedRuntime`, `Process`, `Scheduler`, and `SendableValue` for cooperative and multi-threaded execution of Hiko programs.
- **Structured concurrency builtins**: added `spawn` and `await_process` for child process orchestration.
- **Async I/O suspension**: unhandled effect-style I/O now suspends processes through the runtime instead of forcing direct blocking calls.
- **I/O backend abstraction**: added pluggable I/O backends plus a mock backend for deterministic tests.

### Capabilities and Tooling

- **Capability-based VM builder**: added `VMBuilder` policies for core, filesystem, HTTP, exec, heap, and fuel limits.
- **Policy-compiled VMs**: `hiko build-vm` now generates standalone binaries from TOML policy files.
- **Agent harness**: added `hiko-harness` plus repo tools for agentic coding workflows.
- **Example runner tool**: moved the example harness to `tools/run_all.hml`, with per-example pass/fail output and elapsed milliseconds.

### Builtins and Standard Library Surface

- **Filesystem capabilities**: added sandboxed file and directory builtins, hashline file editing helpers, and recursive/glob helpers.
- **HTTP surface**: added general HTTP builtins plus JSON, MessagePack, and raw-bytes response helpers.
- **Bytes and randomness**: added `Bytes`, `http_bytes`, `random_bytes`, and a pure RNG API with seeded generators.
- **Utility builtins**: added regex helpers, JSON helpers, `sleep`, `string_join`, `epoch_ms`, and `monotonic_ms`.

### Correctness

- **Deep resume fixes**: fixed continuation corruption in non-tail resume contexts and added regressions for large direct-resume loops and pending-application restore.
- **Blocked continuation errors**: `resume_blocked` now reports invalid continuations instead of failing silently.
- **Filesystem root enforcement**: path checks now canonicalize roots and targets, reject traversal and symlink escape, and share one implementation across VM and heap checks.
- **Sandboxed filesystem builtins**: `glob` and recursive directory walking now re-check resolved paths so sandbox escapes fail closed.

### Examples and Documentation

- Added examples for exec, regex, JSON, pipelines, effects with I/O, typed JSON, testing, benchmarking, and agent-oriented workflows.
- Expanded README coverage for policies, generated VMs, and runtime architecture.

## 0.2.0

### Language Features

- **Algebraic effect handlers**: OCaml 5-style shallow handlers with delimited continuations. Declare effects with `effect Name of Type`, perform with `perform Name arg`, handle with `handle expr with return x => ... | Effect x k => ...`, and resume captured continuations with `resume k value`. Supports nested handlers, recursive handlers, and patterns like generators, mutable state, and structured error handling.
- **Desugaring pass**: list literals, `andalso`/`orelse`, `not`, and parentheses are desugared to core AST before type checking. The compiler and type checker no longer special-case surface syntax.
- **Constant folding**: compile-time evaluation of integer/float arithmetic, string concatenation, comparisons, negation, and branch elimination on literal conditions.
- **Effect type checking**: `perform` validates argument types against effect declarations. Unknown effects are caught at compile time.
- **Escape sequences**: `\r`, `\0`, and `\xHH` (hex byte) added to string and char literals.

### Performance

- **Rc captures**: closure captures use `Rc<[Value]>` instead of `Vec<Value>`. Cloning on every function call is now a refcount bump instead of a heap allocation.
- **O(arity) call dispatch**: `Op::Call` copies arguments in O(arity) instead of O(stack_depth) via `Vec::remove`.
- **String constant interning**: `Op::Const` for strings caches the `GcRef` after first allocation. Loops that load the same string constant pay zero clones.
- **Indexed globals**: global variables stored in `Vec<Value>` indexed by slot ID. `GetGlobal`/`SetGlobal` is a single array index instead of string hashing.
- **GC trigger fix**: removed `free_list.is_empty()` guard from `should_collect` that could suppress collection indefinitely.
- **String interning**: all AST identifiers use `Symbol(u32)` instead of `String`. Cloning AST nodes copies u32 values instead of heap-allocating strings.
- **Zero-copy parsing**: parser uses `mem::take` to move strings out of tokens instead of cloning.
- **Iterative list display**: `println` on cons-lists prints `[a, b, c]` iteratively instead of recursing (prevents stack overflow on deep lists).

### Correctness

- **Pattern test cleanup**: failed pattern match arms now pop test temporaries from the stack via per-fail-point trampolines. Fixes the `[x]` pattern scoping bug where variables from failed arms leaked into subsequent arms.
- **Checked negation**: `Op::Neg` uses `checked_neg()` to detect overflow on `i64::MIN`.
- **Safe pop**: `pop()` returns `Result` instead of panicking on stack underflow.
- **Safe heap access**: `heap.get()` returns `Result` instead of panicking on dangling or out-of-range `GcRef`.
- **Overflow checks**: `patch_jump` and `add_constant` use `try_from` to detect bytecode size and constant pool overflow instead of silently wrapping.
- **Parser depth limit**: recursion depth capped at 256 to prevent stack overflow on deeply nested input.
- **Structural equality**: `assert_eq` compares tuples and ADTs structurally (was always false for non-string heap objects).
- **Negative index safety**: `bi_substring` uses `usize::try_from` instead of `as usize` cast for negative values.

### Architecture

- **Two-pass compilation**: type inference runs across all declarations before any codegen. All type errors are reported before bytecode is generated. Imported files are parsed, desugared, and type-checked in pass 1, compiled from cache in pass 2.
- **Typed codegen**: type inference stores resolved types in `expr_types` map keyed by `Span`. The compiler queries it to emit type-specific opcodes (e.g., `NegFloat` for float negation).
- **GcRef encapsulation**: inner field changed from `pub` to `pub(crate)`. VM heap is private with `heap_live_count()` accessor.
- **Dead opcodes removed**: `EqBool`, `NeBool`, `EqChar`, `NeChar`, `EqString`, `NeString`, `EqFloat`, `NeFloat` removed (never emitted by compiler). Polymorphic `Eq`/`Ne` handle all equality.
- **Opcode renames**: `NegInt` to `Neg`, `EqInt` to `Eq`, `NeInt` to `Ne` (these are polymorphic, not int-specific).

### File Extension

- Changed from `.hk` to `.hml` (no conflicts with any known format).

### Documentation

- Added comprehensive README with language syntax, effect handler examples, architecture overview, and implementation details.
- Removed em dashes from all source comments and documentation.

### Examples

New examples: `fizzbuzz`, `fibonacci_print`, `generator` (yield/collect), `state` (get/put effects), `exceptions` (error handling via effects), `quicksort`, `binary_tree` (BST with insert/search/traverse), `word_count`.

### HTTP

- `http_get` now returns `(Int, (String, String) list, String)` with status code, response headers as key-value pairs, and body (was `String` body only).

## 0.1.0

Initial release. A strict, statically typed, ML-family scripting language anchored in Core SML semantics.

### Language

- **Core SML expressions**: let/val bindings, if/then/else, case/of, fn lambdas, function application, tuples, lists (`[]`, `::`, `[a, b, c]`), type annotations.
- **Declarations**: `val`, `val rec`, `fun` (including clausal definitions with `|` and mutual recursion with `and`), `datatype`, `type` aliases, `local ... in ... end`.
- **Type system**: Hindley-Milner type inference (Algorithm W) with value restriction for let-polymorphism. Built-in types: `Int` (i64), `Float` (f64), `Bool`, `Char`, `String`, `Unit`. Type constructors: tuples, lists, arrows, user-defined datatypes.
- **Pattern matching**: wildcards, variables, literals (int, float, string, char, bool), constructors, tuples, cons (`x :: xs`), list patterns, as-patterns, nested patterns. Left-to-right, first-match semantics.
- **Exhaustiveness checking**: Maranget usefulness algorithm. Non-exhaustive matches are compile-time errors. Redundant clauses produce warnings.
- **Monomorphic operators**: `+`, `-`, `*`, `/`, `mod` for Int; `+.`, `-.`, `*.`, `/.` for Float; `^` for String; `<`, `>`, `<=`, `>=` for Int; `<.`, `>.`, `<=.`, `>=.` for Float; `=`, `<>` for scalar equality.
- **Imports**: `use "path/to/file.hk"` with relative path resolution, cycle detection, and single-evaluation semantics.

### Compiler and VM

- **Bytecode compiler**: direct AST walk producing 57 opcodes. Two-pass pattern compilation (test phase then bind phase).
- **Stack-based VM**: `Vec<Value>` stack with `Vec<CallFrame>` frames. `Value` is `Copy` (16 bytes, no reference counting).
- **Tail-call optimization**: `TailCall` opcode reuses the current call frame. Propagated through if/case/let branches.
- **Mark-and-sweep GC**: index-based `GcRef(u32)` into a `Vec<Option<HeapObject>>` arena. Worklist-based marking avoids stack overflow. Free-list reuse with adaptive collection threshold.
- **Rich diagnostics**: source-located error messages via `codespan-reporting`. Bytecode spans track back to source positions.

### Builtins

27 built-in functions: `print`, `println`, `read_line`, `int_to_string`, `float_to_string`, `string_to_int`, `char_to_int`, `int_to_char`, `int_to_float`, `string_length`, `substring`, `string_contains`, `trim`, `split`, `sqrt`, `abs_int`, `abs_float`, `floor`, `ceil`, `read_file`, `write_file`, `file_exists`, `list_dir`, `remove_file`, `create_dir`, `http_get`, `exit`, `panic`, `assert`, `assert_eq`.

### Standard Library

Written in Hiko: `stdlib/list.hk` (map, filter, foldl, foldr, length, reverse, append, nth, zip, take, drop, all, any, find), `stdlib/option.hk` (is_some, is_none, map_option, get_or, flat_map_option), `stdlib/either.hk` (map_right, map_left, is_left, is_right, from_left, from_right).

### Correctness Fixes (included in 0.1.0)

- Four type inference bugs (occurs check, let-polymorphism, constructor arity, recursive binding).
- Five cross-phase correctness issues (type checker/compiler interaction).
- Four exhaustiveness checker gaps (nested ADTs, fn patterns, distinct literals).
- TCO for clausal functions and builtins.
- Safe opcode decoding with explicit discriminants.
- Circular import detection (separate loading vs loaded state).
- Integer overflow detection with checked arithmetic.
- Span tracking for source-located runtime errors.
