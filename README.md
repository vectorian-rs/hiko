# Hiko

Hiko is a statically typed scripting language derived from Standard ML. It runs on a bytecode VM written in Rust.

## Why Hiko?

A script that checks a build report might need to read one file. It shouldn't
need permission to run a shell command or make an HTTP request. Hiko lets you
check the script's types before running it and choose what it can do at runtime.

That separation is useful for short-lived tools and agent-written scripts.
You can review the code and its permissions independently, then run the same
script under a different policy without editing it.

## Features

- **Type inference.** Write functions without annotating every parameter. Use
  `check` to catch type errors without executing the script.
- **Data types and pattern matching.** Model the cases your tool handles with
  datatypes. Hiko reports missing cases and redundant patterns.
- **Explicit permissions and limits.** Control filesystem access, HTTP requests
  and command execution. Set fuel and heap limits to bound a run.
- **Concurrent tasks.** Spawn and join Hiko processes. Choose a
  single-threaded runtime or multiple workers with asynchronous I/O.
- **Local effects (research).** A handler can answer an operation where it was
  requested or abort to the handler. Handlers stay local to the process.

Coming from Standard ML? See [what changes in Hiko](docs/language/sml-deltas.md).
For implementation details, see the [runtime](docs/architecture/runtime.md)
and [VM](docs/architecture/vm.md).

## Quick Start

Fetch the Hacker News front page and print its HTTP status. The
[script](examples/http/hacker_news.hml) is already in the repository:

```sml
import Http.Client
import Std.Int
import Std.Result
import Std.Stdio

val _ =
  case Client.get "https://news.ycombinator.com/" of
      Result.Ok (status, _, _) => Stdio.println ("HTTP " ^ Int.to_string status)
    | Result.Err _ => Stdio.println "Request failed"
```

A **policy** specifies which operations a script can use and sets resource
limits. [`hiko.toml`](hiko.toml) maps the name `hacker-news` to
[its policy file](policies/hacker-news.policy.toml). It allows HTTP GET only
for `news.ycombinator.com`, integer-to-string conversion, and printing a line.
Importing `Http.Client` alone doesn't grant network access.

From the repository root, serve the bundled libraries for installation:

```bash
python3 -m http.server 8000 -d libraries --bind 127.0.0.1
```

In another terminal at the repository root, install the modules, check the
script without making a request, then run it:

```bash
cargo run -p hiko-cli -- install
cargo run -p hiko-cli -- check --policy hacker-news examples/http/hacker_news.hml
cargo run -p hiko-cli -- run --policy hacker-news examples/http/hacker_news.hml
```

You can stop the local server after `install`. The checker prints `OK`.
The script prints the status returned by Hacker News, for example `HTTP 200`,
or `Request failed` if the client returns an error.

Try replacing `--policy hacker-news` with `--policy core` in the last command.
Hiko rejects the GET before sending it because `core` doesn't grant HTTP access.

### Optional release builds

```bash
cargo build --release -p hiko-cli

# Regex, JSON and date builtins are not in the default build
cargo build --release -p hiko-cli --features builtin-all

# GitHub and AWS are extensions (docs/architecture/extensions.md)
cargo build --release --locked --manifest-path extensions/Cargo.toml --features ext-github,ext-aws
extensions/target/release/hiko modules
extensions/target/release/hiko modules --config hiko.toml --policy sre-cloudwatch --json
```

## Language Overview

### Values and Bindings

```sml
val x = 42
val pi = 3.14159
val name = "Hiko"
val yes = true
val ch = #"A"
val pair = (1, 2)
val xs = [1, 2, 3]
val _ = Stdio.println "hello"
```

Builtins live in modules: `import Std.Stdio` provides `Stdio.println`.

### Functions

```sml
(* Named functions *)
fun double x = x * 2

(* Multi-argument (curried) *)
fun add (a : Int) b = a + b

(* Anonymous functions *)
val inc = fn x => x + 1

(* Clausal definition with pattern matching *)
fun fact 0 = 1
  | fact n = n * fact (n - 1)

(* Mutual recursion *)
fun even 0 = true
  | even n = odd (n - 1)
and odd 0 = false
  | odd n = even (n - 1)
```

### Types and Selective Imports

Named types start uppercase, type variables start lowercase, and type
applications use parentheses. Imports can select a type and its constructors
independently:

```sml
import Std.Result (type Result, Ok)
import Std.Option (type Option)

val answer : Result(Int, String) = Ok 42
val count : Option(Int) = Option.Some 42
```

`type Result` makes the type name unqualified. `Err` is still `Result.Err`.

### Algebraic Data Types

```sml
datatype Option(a) = None | Some of a

datatype Shape = Circle of Float
               | Rect of Float * Float

fun area s = case s of
    Circle r => 3.14159 *. r *. r
  | Rect (w, h) => w *. h
```

### Pattern Matching

```sml
fun describe xs = case xs of
    []          => "empty"
  | [x]         => "singleton"
  | x :: y :: _ => "two or more"

(* Exhaustiveness and redundancy checked at compile time *)
```

### Generators and State

A [generator](examples/functional/generator.hml) returns either `Done` or an
item paired with a function that produces the rest. This range includes both
endpoints. At `lo = hi`, it yields the last item with an empty tail. It only
adds one when `lo < hi`, so even the largest `Int` is a safe upper bound.

```sml
import Std.Int
import Std.Ordering (Smaller, Bigger, Equal)

datatype Stream(a) = Done | Next of a * (Unit -> Stream(a))

fun range lo hi () =
  case Int.compare (lo, hi) of
      Bigger => Done
    | Equal => Next (lo, fn () => Done)
    | Smaller => Next (lo, range (lo + 1) hi)

fun sfold f acc s =
  case s () of
      Done => acc
    | Next (x, rest) => sfold f (f (acc, x)) rest

val total = sfold (fn (acc, x) => acc + x) 0 (range 1 10)   (* total = 55 *)
```

State is passed along as an argument and returned (see `examples/functional/state.hml`).

### Algebraic Effects (Research)

Effects are a research feature, isolated from the core language. Two uses are
supported: a **provider** answers a request and resumes at once, and an
**abort** handler ignores `k` to exit early. Recoverable errors
use `Std.Result`. See [docs/language/effects.md](docs/language/effects.md):

```sml
effect Log of String

(* Provider: the caller decides where log messages go *)
fun with_console_log f =
  handle f ()
  with return x => x
     | Log msg k => let val _ = Stdio.println msg in resume k () end

effect Found of Int

fun scan xs =
  case xs of
      [] => ()
    | x :: rest => if x < 0 then perform Found x else scan rest

(* Abort: stop at the first negative number, or return 0 *)
fun first_negative xs =
  handle let val _ = scan xs in 0 end
  with return x => x
     | Found n _ => n
```

### Type System

Hindley-Milner with the value restriction:

```sml
(* Types are inferred *)
fun compose f g = fn x => f (g x)
(* compose : (a -> b) -> (c -> a) -> c -> b *)

(* Type annotations supported *)
val x : Int = 42

(* Monomorphic operators, SML-97 style *)
val sum = 1 + 2          (* int arithmetic: + - * / mod *)
val avg = 1.0 +. 2.0     (* float arithmetic: +. -. *. /. *)
val msg = "a" ^ "b"      (* string concatenation: ^ *)
```

### Imports

```sml
import Std.List
import Std.Option

val xs = List.map (fn x => x * 2) [1, 2, 3]
```

`import Proj.Util` names the current project's own `src/Util.hml`; package
imports resolve through `hiko.toml` and the lockfile.

### Pipelines

```sml
import Std.Filesystem
import Std.List
import Std.Result
import Std.String

fun lines s = String.split "\n" s
fun count xs = List.length xs

(* Ok n, or Err with a Filesystem.Error if the file cannot be read *)
val fn_count =
  Filesystem.run (fn () => Filesystem.read_text "examples/filesystem/pipeline.hml")
  |> Result.map lines
  |> Result.map (List.filter (String.starts_with "fun "))
  |> Result.map count
```

`|>` is left-associative and desugars to ordinary application, so `x |> f` means `f x`.

### Builtins

Builtins are module functions; the bare aliases were removed by the #186
cutover and name their replacement when used.

| Function | Type | Description |
|---|---|---|
| `Stdio.print` / `Stdio.println` | `String -> Result.Result(Unit, Stdio.Error)` | Output to stdout |
| `Int.to_string` | `Int -> String` | Convert int to string |
| `Float.to_string` | `Float -> String` | Convert float to string |
| `Int.of_string` | `String -> Result.Result(Int, Int.Error)` | Parse string to int |
| `String.length` | `String -> Int` | Character count |
| `String.substring` | `Int -> Int -> String -> Result.Result(String, String.Error)` | Extract substring |
| `String.split` | `String -> String -> List(String)` | Split by delimiter |
| `String.trim` | `String -> String` | Trim whitespace |
| `Filesystem.read_text` / `Filesystem.write_text` | effectful, under `Filesystem.run` | Read/write file contents |
| `Client.get` (`Http.Client`) | `String -> Result.Result(Int * Client.Headers * String, Client.Error)` | HTTP GET returning `(status, headers, body)` |
| `Testing.check` / `Testing.equal` | `Bool -> String -> Unit` / `a -> a -> String -> Unit` | Runtime assertions |

## Architecture

The `hiko-vm` crate uses no `unsafe` Rust. Both cooperative runtimes share
the same bytecode VM.

```
Source (.hml)
  |
  v
Lexer ──> Tokens
  |
  v
Parser ──> Surface AST        (precedence-climbing recursive descent)
  |
  v
Desugar ──> Core AST           (list literals, andalso/orelse, not, |>, paren)
  |
  v
Type Inference ──> Typed AST   (Algorithm W, Hindley-Milner)
  |
  v
Exhaustiveness ──> Warnings    (Maranget usefulness algorithm)
  |
  v
Compiler ──> Bytecode          (79 opcodes, two-pass pattern compilation)
  |
  v
VM ──> Execution               (stack-based, mark-and-sweep GC)
```

### Crate Structure

| Crate | Description |
|---|---|
| `hiko-syntax` | Lexer, parser, AST, pretty-printer, desugaring pass |
| `hiko-types` | HM type inference, exhaustiveness/redundancy checking |
| `hiko-compile` | Bytecode compiler, opcode definitions, chunk format |
| `hiko-vm` | Stack-based VM, mark-and-sweep GC, builtin adapters |
| `hiko-std-native` | VM-independent native Std engines |
| `hiko-cli` | CLI entry point (`run` and `check` commands) |

### Key Implementation Details

**Parser.** Hand-written precedence-climbing recursive descent. Each precedence level is a separate function (`parse_pipe` > `parse_orelse` > `parse_andalso` > `parse_comparison` > `parse_cons` > `parse_addition` > `parse_multiplication` > `parse_app` > `parse_atom`), from loosest to tightest binding.

**Desugaring.** AST-to-AST pass that eliminates syntactic sugar before type-checking:
- `[1, 2, 3]` becomes nested `1 :: 2 :: 3 :: []`
- `andalso`/`orelse` become `if-then-else`
- `not e` becomes `if e then false else true`
- `x |> f` becomes `f x`
- `(e)` unwrapped

**Type Inference.** Algorithm W with the SML value restriction. Polymorphic types are generalized only at `val` bindings of syntactic values. Types are unified with occurs-check to prevent infinite types.

**Exhaustiveness Checking.** Based on Maranget's "Warnings for pattern matching" (JFP 2007). Uses the usefulness algorithm: a match is exhaustive iff the wildcard pattern is not useful against the existing clauses. Reports both missing cases and redundant clauses.

**Bytecode Compiler.** Direct walk of the typed AST producing 79 opcodes. Two-pass pattern compilation (test-then-bind) with tail-call optimization propagated through `if`/`let`/`case` branches.

**VM.** Stack-based with `Vec<Value>` stack and `Vec<CallFrame>` frames. `Value` is `Copy` (no Rc, no Drop), 16 bytes, passed by value. Heap objects referenced via `GcRef(u32)` indices into the GC arena.

**Garbage Collector.** Mark-and-sweep with worklist-based marking (avoids stack overflow on deep object graphs), free-list reuse, and adaptive collection threshold.

**Effect Handlers (research).** `perform` finds the nearest matching handler. A provider clause, whose every path ends in `resume k e`, is compiled to a closure that runs at the perform site with its handler hidden; nothing is copied or allocated per request. An abort clause, which does not use `k`, unwinds to the handler. Continuations are not values. See [docs/language/effects.md](docs/language/effects.md).

**Tail-Call Optimization.** The `TailCall` opcode reuses the current call frame instead of pushing a new one. Propagated through `if`/`case`/`let` branches so tail-recursive functions run in constant stack space.

**Runtime Limits.** Heap size and fuel are configurable through `VMBuilder` or run config files. The VM also has fixed hard limits of `hiko_vm::DEFAULT_MAX_STACK_SLOTS` (`65536` value-stack slots) and `hiko_vm::DEFAULT_MAX_CALL_FRAMES` (`65536` call frames). These are current runtime guards, not config knobs.

## Standard Library

- **`libraries/Std-v0.1.0/modules/List.hml`**: `map`, `filter`, `foldl`, `foldr`, `length`, `reverse`, `append`, `nth`, `zip`, `take`, `drop`, `all`, `any`, `find`
- **`libraries/Std-v0.1.0/modules/Option.hml`**: `is_some`, `is_none`, `map`, `map_option`, `with_default`, `get_or`, `or_else`, `unwrap_or_else`, `flat_map_option`
- **`libraries/Std-v0.1.0/modules/Either.hml`**: `map_right`, `map_left`, `is_left`, `is_right`, `from_left`, `from_right`
- **`libraries/Std-v0.1.0/modules/Result.hml`**: `Ok` / `Err`, `map`, `map_err`, `bind`, `and_then`, `compose`, `tee`, `tee_err`, `map2`, `both`, `fanout`, `all`, `sequence`, `traverse`, `validate2`, `validate_both`, `validate_fanout`, `validate_all`, `validate_traverse`, `flatten`, `fold`, `or_else`, `unwrap_or`
- **`libraries/Std-v0.1.0/modules/Fiber.hml`**: `spawn`, `join`, `cancel`, `both`, `all`, `first`, `any`

## Examples

[`examples/README.md`](examples/README.md) lists every example by topic:
language features, modules, effects, host builtins, and the limit and policy
examples that must fail.

## Agent Workflow

Hiko is designed for building sandboxed agent scripts with least-privilege run configs. The typical setup uses an AI agent as the orchestrator, [mise](https://mise.jdx.dev/) as the task runner, and hiko as the execution engine.

```
Agent (Claude, etc.)
  └── mise run analyze        → ./dist/data-reader analyze.hml
  └── mise run deploy         → ./dist/infra-prod-deploy deploy.hml
  └── mise run notify         → ./dist/slack-notifier notify.hml
```

### Setup

Save this policy as `reader.toml`. It allows printing and reading text files
under the current directory:

```toml
[limits]
max_fuel = 10_000_000
max_io_bytes = 67_108_864
max_host_work = 10_000_000
max_heap = 500_000

[capabilities.stdio.println]
enabled = true

[capabilities.filesystem.read_text]
enabled = true
folders = ["."]
```

From the repository root, generate a VM with that policy built in:

```bash
cargo run -p hiko-cli -- build-vm reader.toml --hiko-path .
cd hiko-vm-reader && cargo build --release

# Run scripts with it
./target/release/hiko-vm-reader my_script.hml
```

### Run Config Files

Each run config (policy file) defines a capability boundary.
- `hiko run [--config <hiko.toml>] [--policy <name>] script.hml` requires a runtime
  policy. Without `--config`, the CLI finds the project above the canonical script
  and requires the working directory to be inside it. With `--config`, that
  manifest supplies policy; imports still use the script project's lockfile.
  The manifest maps names under `[policies.<name>]` and selects a default with
  `[defaults].policy`. `--policy core` selects the explicit former core surface in
  `policies/core.policy.toml`; other named policies grant their listed capabilities.
  Policy paths must stay inside their manifest directory, including symlinks.
  `check` can type-check without a policy and never executes the program.
  Named imports resolve offline. After a local override, a matching host bundle
  supplies verified sources. Other packages need the verified installed cache;
  run `hiko install` to populate or repair it.
- `hiko modules [--json]` lists compiled extension modules and their providers, without a project. With `--config hiko.toml [--policy <name>]` it lists only those enabled by that policy (default: the manifest's policy). It neither checks package pins nor grants operations.
- `hiko build-vm <run-config.toml>` bakes one run config into a generated binary.
  The VM omits disabled core builtins but registers all builtins exported by
  selected providers. Each provider is responsible for enforcing its own
  [operation policy](docs/architecture/extensions.md).
  Use `--lock <hiko.lock.toml>` to seal the locked modules into the binary and
  `--script <entry.hml>` to seal the entry and its transitive `Proj` imports (see [imports](docs/language/imports.md#generated-artifacts)).

Path rules:
- relative `entry` and filesystem `folders` are resolved from the current working directory
- absolute paths are allowed
- `..` is rejected in run config paths; the intended workflow is to run from the repo root and use `./...` paths
- direct CLI script arguments are separate from run config paths and may still use `..` for one-off invocations

```toml
# infra-prod-deploy.toml
[limits]
max_fuel = 50_000_000
max_io_bytes = 67_108_864
max_host_work = 10_000_000
max_heap = 1_000_000

[capabilities.stdio.println]
enabled = true

[capabilities.filesystem.read_text]
enabled = true
folders = ["/deploy"]

[capabilities.filesystem.write_text]
enabled = true
folders = ["/deploy"]

[capabilities.http.client.request]
enabled = true
allowed_hosts = ["deploy.internal.example.com"]

[capabilities.system.exit]
enabled = true
```

`hiko build-vm` generates a standalone Rust crate (`hiko-vm-{config-name}/`).
Its `src/main.rs` contains the VM builder calls and any selected providers’
configuration. The binary does not read a run config file at startup.

```
configs/reader.toml             ← human writes this
    │
    ▼  hiko build-vm
hiko-vm-reader/
├── Cargo.toml                  ← pulls hiko crates from crates.io
└── src/main.rs                 ← config baked in as Rust code
    │
    ▼  cargo build --release
hiko-vm-reader/target/release/  ← single binary, config-locked
```

A sealed artifact (`--lock`, `--script`) also gets `src/embedded.rs`, which lists every embedded module with its BLAKE3 hash, the sources under `sealed/`, and a `build.rs` that refuses to build if a module no longer matches its hash. Locked library imports use only those sources, without a runtime lockfile, cache or network lookup. Selected providers supply their own modules. `--hiko-path <checkout>` makes the generated crate depend on a local hiko checkout instead of crates.io. When the config selects any provider, pass the checkout that provider uses, even for an absolute provider path.

Review the generated `src/main.rs` for registrations, command allowlists and limits. For a provider-enabled VM, also review `Cargo.toml` and the selected provider exports and sources. Commit the generated sources alongside your run config TOML. The `target/` directory is gitignored.

### Orchestration with mise

[mise](https://mise.jdx.dev/) provides a self-documenting task layer so anyone on the team can see what the project can do with `mise tasks`.

```toml
# mise.toml
[tasks.build]
description = "Build a config-locked VM binary"
run = """
set -e
config="configs/${1}.toml"
hiko build-vm "$config"
cargo build --release --manifest-path "hiko-vm-${1}/Cargo.toml"
mkdir -p dist
cp "hiko-vm-${1}/target/release/hiko-vm-${1}" "dist/${1}"
cp "hiko-vm-${1}/LICENSE.pfds" dist/
"""

[tasks.run]
description = "Run an agent script with its config-locked VM"
run = """
agent="$1"; shift; script="$1"; shift
"dist/${agent}" "$script" "$@"
"""

[tasks.dev]
description = "Run a script with an explicit project policy"
run = "hiko run \"$@\""

[tasks.check]
description = "Type-check a script without running it"
run = "hiko check \"$@\""

[tasks.build-all]
description = "Build all config VMs"
run = """
for config in configs/*.toml; do
  name=$(basename "$config" .toml)
  mise run build "$name"
done
"""
```

```bash
mise run build reader          # Build the reader VM
mise run run reader analyze.hml # Run a script sandboxed
mise run dev analyze.hml        # Quick iteration with the project default policy
mise run check analyze.hml      # Type-check only
mise run build-all              # Build all config VMs
```

## Coding Agents

Codex and Claude Code share the repository instructions in [AGENTS.md](AGENTS.md)
and the roles in [docs/prompts/index.md](docs/prompts/index.md). See
[Coding Agent Workflow](docs/project/agent-workflow.md) for role selection and
conditional tool guidance.

Use [the issue-cycle prompt](docs/prompts/issue-cycle.md) to run or resume one
issue through Plan → Implement → Verify → Present → Advance. In-scope fixes
repeat implementation and verification; the maintainer approves plan revisions
and merges ready PRs. Progress and evidence stay in the issue checkpoint.

## Testing

```bash
cargo test           # Run all 228 tests
cargo test -p hiko-vm    # VM tests only
cargo test -p hiko-types # Type inference tests only
```

Test coverage spans lexer, parser, type inference, exhaustiveness checking, bytecode compilation, VM execution, effect handlers, GC collection, and stdlib integration.

## License

MIT. The ordered dictionary adapts algorithms from pfds under BSD-3-Clause.
Distribute the [complete notice](crates/hiko-dict/LICENSE.pfds) with binaries
that include `builtin-dict` (including default builds). `build-vm` writes a
copy to `LICENSE.pfds` in each generated crate; ship it with the runner.
