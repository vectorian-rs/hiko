# Hiko

Hiko is a statically typed scripting language derived from Standard ML. Whether
you write a script or an AI agent proposes it, you can check its types before
it runs. You choose which operations it may use and set limits on work, heap
and I/O. You still need a test to tell whether it did the right thing.

## Quick Start

Print `Hello, world!` without giving the script network or filesystem access.
Use a fresh checkout, two terminals, Git, Rust with Cargo (tested with 1.99.1)
and Python 3 (tested with 3.13). Start both terminals in the repository root, beside
[`hiko.toml`](hiko.toml). The first build may download Rust dependencies.

**1. Build the CLI in terminal one.** The default build is enough for this example.

```sh
cargo build --locked -p hiko-cli
```

**2. Serve the bundled libraries in terminal one.** Use only the loopback address.
If port 8000 is busy, stop here. Do not install from an unknown server.

```sh
python3 -m http.server 8000 -d libraries --bind 127.0.0.1
```

**3. Install the modules in terminal two.** `install` checks the module hashes,
populates `.hiko-cache/` and can rewrite [the module lockfile](hiko.lock.toml).
Check that it still matches the checkout.

```sh
target/debug/hiko-cli install
git diff --exit-code HEAD -- hiko.lock.toml
```

Expect `is up to date` and no diff. Stop the server with Ctrl+C in terminal one.
If the lockfile changed, inspect the diff before continuing.

**4. Check and run [the greeting](examples/basics/hello.hml) in terminal two.**
Use only these commands on subsequent runs. The CLI reads the installed modules
offline. Repeat steps 2 and 3 to repair a missing or damaged cache.

```sh
target/debug/hiko-cli check --policy core examples/basics/hello.hml
target/debug/hiko-cli run --policy core examples/basics/hello.hml
```

`check` prints `OK` without executing the script. `run` prints `Hello, world!`
followed by a newline. The CLI reports the selected policy on standard error.

For an optional **live** request, see the [Hacker News example](examples/http/hacker_news.hml)
and its [network policy](policies/hacker-news.policy.toml). It needs `--policy hacker-news`, not `core`.

## What can a check catch?

The greeting imports a module, binds a string and passes it to a function:

```sml
import Std.Stdio

val greeting = "Hello, world!"
val _ = Stdio.println greeting
```

Use this check before running a change from an agent. Run only reviewed code with
[`core`](policies/core.policy.toml). It grants access to environment variables,
standard I/O, time and Hiko processes. It is not a minimal sandbox.

Save a copy as `trial.hml` in the repository root. Replace `Stdio.println greeting`
with `Stdio.println 42`. Run the check below. Expect a type error: `println`
needs a `String`, not an `Int`.

```sh
target/debug/hiko-cli check --policy core trial.hml
```

Restore `Stdio.println greeting`. Check again. Run the script only after `OK`.

```sh
target/debug/hiko-cli check --policy core trial.hml
target/debug/hiko-cli run --policy core trial.hml
```

Compare the output with `Hello, world!` and its final newline. Changing the greeting
to `"Goodbye!"` would pass the same check and have permission to print the wrong answer.

## Run Config Files

A policy is a run config file. The host chooses one for `run`. The project
manifest maps names to files and selects a default if you omit `--policy`.
This repository’s default is **not** `core`. Without `--config`, the CLI looks
up from the resolved script path for the manifest. Work inside that project.
An explicit `--config` selects the policy manifest, not a different [lockfile for imports](docs/language/imports.md).

Keep policy files inside the manifest directory, even through symlinks.
Relative `entry` and filesystem `folders` paths in a policy start at the working
directory. They cannot contain `..`.

An import makes a name available. It grants no permission. Try these commands
separately. The last two **should fail**.

```sh
target/debug/hiko-cli check --policy core examples/filesystem/glob_walk.hml
target/debug/hiko-cli check --strict --policy core examples/filesystem/glob_walk.hml
target/debug/hiko-cli run --policy core examples/filesystem/glob_walk.hml
```

- Ordinary `check` prints `OK`. It can defer permission checks until a call.
- `--strict` checks even unused imported function bodies. Look for the missing
  `[capabilities.filesystem.glob_matches]` grant among the diagnostics.
- `run` prints the heading, then stops at `glob` without listing files. The
  earlier output remains. Review the [requested operations](examples/filesystem/glob_walk.hml)
  before granting access. Neither check runs the script.

Permission and budgets are separate. [Try a four-byte output limit](docs/index.md#start-with-a-script)
to see an authorized print stop before it writes anything.

## Six engineering principles

The [design goals](docs/project/whitepaper.md) explain why Hiko exists.
The [engineering roadmap](docs/project/engineering-roadmap.md) describes what remains to prove.

| Principle | How to check it, or what remains open |
| --- | --- |
| Coherent semantics | Match [absence (`None`)](examples/error-handling/option.hml) or a [recoverable error (`Err`)](examples/error-handling/error_handling.hml) as values. A terminal policy stop returns neither. See [error handling](docs/language/error-handling.md). |
| Small, understandable architecture | The [generator](examples/functional/generator.hml) produces a stream with a datatype and closures, without a new language construct. |
| Trustworthy execution boundaries | Compare the permitted heading with the denied file search [under the same policy](#run-config-files). |
| Behavioral correctness | The generator checks the sum of 1 through 10 against `55`. A wrong integer still has the right type. |
| Reproducible performance | Open question: can another reader repeat a comparison with the same inputs and environment? Keep [raw results and invalid runs](docs/measurements/index.md). |
| Measured agent effectiveness | In the [paired Code Mode task](docs/rnd/code-mode-benchmark.md), closing item 7 is permitted in both queues but harms one. The control is handwritten, not a model score. Does guidance reduce harmful proposals? |

## Where to go next

- **Find a task:** start with the [documentation map](docs/index.md).
- **Write a script:** choose an [example by topic](examples/README.md) or look up [language rules](docs/language/index.md).
- **Port existing code:** check [differences from Standard ML](docs/language/sml-deltas.md) and [current type syntax](docs/language/definition.md#type-syntax). Replace `use` with [imports](docs/language/imports.md#import) and bare builtins with [module functions and current policy keys](docs/builtins/builtin-audit.md). See the [migration from local effects](docs/language/effects.md).
- **Understand a run:** follow the [Rust compiler and bytecode VM](docs/architecture/index.md), inspect [permissions](docs/builtins/index.md) or [seal modules into a runner](docs/language/imports.md#generated-artifacts).
- **Check a claim:** start with [verification](docs/verification/index.md) or [research and experiments](docs/rnd/index.md).

### Optional release builds

The default CLI omits regex, JSON and date builtins. Build with `builtin-all`
for the [full examples setup](examples/README.md). Cargo features make operations
available; the policy still controls their use. For GitHub and AWS, use the
[separate extension build with `ext-github,ext-aws`](docs/architecture/extensions.md#turning-one-on).

## Testing

Install Bun (see [tool versions](mise.toml)) for contributor tooling. Follow the
[development standard](docs/project/dev-standard.md) for workspace checks.
Run the CLI example tests from the repository root:

```sh
cargo test --locked -p hiko-cli --test examples
```

For agent-assisted contributions, start with [repository instructions](AGENTS.md)
and the [coding agent workflow](docs/project/agent-workflow.md).

## License

MIT. The ordered dictionary adapts algorithms from pfds under BSD-3-Clause.
Distribute the [complete notice](crates/hiko-dict/LICENSE.pfds) with binaries
that include `builtin-dict` (including default builds). `build-vm` writes a
copy to `LICENSE.pfds` in each generated crate; ship it with the runner.
