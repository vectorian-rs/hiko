# Examples

Run commands from the repository root. Build the CLI with all builtins for
examples that use regex, JSON or dates:

```sh
cargo build --release -p hiko-cli --features builtin-all
python3 -m http.server 8000 -d libraries --bind 127.0.0.1
```

In another terminal, install the modules from the local registry, then run one
example or the whole suite:

```sh
target/release/hiko-cli install
target/release/hiko-cli run --policy core examples/basics/hello.hml
target/release/hiko-cli run --policy test-runner tools/run_all.hml
```

Compilation reads the installed modules offline. Keep the server running for the
local HTTP example. Use the repository default policy instead of `core` for
filesystem and local HTTP examples. The live [Hacker News example](../README.md#quick-start)
uses `--policy hacker-news`.

[The runner](../tools/run_all.hml) discovers scripts recursively. It skips the live
Hacker News and CloudWatch examples, the intentional failures checked by [CLI tests](../crates/hiko-cli/tests/examples.rs)
and the Git benchmark when no local `.git/objects` directory exists (including linked
worktrees). Use `bun scripts/bench.ts` for the benchmark in a worktree.

## Language design examples

[These programs](language-design/) use current Hiko syntax. Run one before and after a
proposed change and compare the caller, not just the type declaration. For example,
[CIDR membership](language-design/networking/cidr.hml) distinguishes an invalid address
from a valid one outside the network. Which checks would a range type remove?

After installing the modules above, run from the repository root:

```sh
cargo build --locked -p hiko-cli --features builtin-json
target/debug/hiko-cli run --strict --policy core examples/language-design/networking/cidr.hml
```

Each file runs independently and exits 0 if its assertions pass. Only `data/json.hml`
needs `builtin-json`. The examples use fixed inputs, not live services or the system clock.

| Directory | Try changing |
| --- | --- |
| [Networking](language-design/networking/) | An IPv4 octet, IPv6 hextet, CIDR prefix or destination port |
| [Date and time](language-design/datetime/) | A leap day, elapsed seconds or UTC offset across midnight |
| [Configuration](language-design/configuration/) | An absent override versus an invalid one, or the order of two limits |
| [Data](language-design/data/) | CSV quoting, a JSON field type or an empty batch of readings |
| [Binary](language-design/binary/) | The byte order of a 16-bit field or the length of a packet |
| [Algorithms](language-design/algorithms/) | A page size, histogram boundary or matrix shape |
| [Domain types](language-design/domain/) | A cent remainder, percentage boundary or identifier type |

### Validated identifiers

[Identifiers](language-design/domain/identifiers.hml) keeps users and orders distinct,
but its public constructors accept any integer. [Validated identifiers](language-design/domain/validated_identifiers.hml)
imports [UserId](../src/Domain/UserId.hml) and [OrderId](../src/Domain/OrderId.hml)
from the root project. Each opaque structure hides its constructor. Call `create` to
check an integer and match the result; use `value` to read back a checked ID.
Even when both IDs contain 42, they are not interchangeable.

```sh
target/debug/hiko-cli check --strict --policy core examples/language-design/domain/validated_identifiers.hml
target/debug/hiko-cli run --strict --policy core examples/language-design/domain/validated_identifiers.hml
```

## Examples by topic

| Topic | Programs | What to try |
| --- | --- | --- |
| Basics | [hello](basics/hello.hml), [factorial](basics/factorial.hml), [fibonacci](basics/fibonacci.hml), [fizzbuzz](basics/fizzbuzz.hml) | Printing, recursion and pattern matching. |
| Functional | [closures](functional/closures.hml), [expr_eval](functional/expr_eval.hml), [generator](functional/generator.hml), [state](functional/state.hml) | Higher-order functions, an expression evaluator, lazy sequences and explicit state. |
| Collections | [binary_tree](collections/binary_tree.hml), [list_ops](collections/list_ops.hml), [quicksort](collections/quicksort.hml) | Tree datatypes, list folds and sorting. |
| Strings | [word_count](strings/word_count.hml), [string_ops](strings/string_ops.hml), [string_utils](strings/string_utils.hml), [regex_demo](strings/regex_demo.hml) | Splitting, trimming, searching and matching. |
| Numerics | [numeric_modules](numerics/numeric_modules.hml) | 32-bit integer, word and float modules. |
| Modules | [import_test](modules/import_test.hml), [cycle_a](modules/cycle_a.hml) | Import [Proj.Math](../src/Math.hml) twice, then try a separate [circular import](../src/CycleA.hml) that must fail. |
| Effects | [effects_overview](effects/effects_overview.hml), [effects_and_io](effects/effects_and_io.hml), [log_plain](effects/log_plain.hml), [log_effect](effects/log_effect.hml) | Providers, aborts and two ways to pass a logger. Set `HIKO_LOG=debug` for more detail. |
| Concurrency | [spawn_stress](concurrency/spawn_stress.hml) | Spawn and await many isolated processes. |
| Filesystem | [file_io](filesystem/file_io.hml), [io_builtins](filesystem/io_builtins.hml), [dir_walk](filesystem/dir_walk.hml), [glob_walk](filesystem/glob_walk.hml), [pipeline](filesystem/pipeline.hml) | Read and write files, walk directories and process matching files. |
| HTTP | [http_effect_wrapper_test](http/http_effect_wrapper_test.hml), [hacker_news](http/hacker_news.hml) | Test mock and local HTTP handlers, or fetch the live Hacker News status with `--policy hacker-news`. |
| JSON | [json](json/json.hml), [json_typed](json/json_typed.hml) | Compare path lookups with pattern matching on JSON values. |
| System | [env_and_time](system/env_and_time.hml), [exec_demo](system/exec_demo.hml), [random_demo](system/random_demo.hml), [rng_demo](system/rng_demo.hml) | Environment, clocks, command policy, entropy and seeded random numbers. |
| Error handling | [option](error-handling/option.hml), [either](error-handling/either.hml), [error_handling](error-handling/error_handling.hml) | Define option and either types, then handle errors with `Std.Result`. |
| Testing | [testing](testing/testing.hml), [stdlib_test](testing/stdlib_test.hml) | Use `Std.Testing` to check values and library functions. |
| Limits | [work_budget_demo](limits/work_budget_demo.hml) | Compare `--policy work-demo-tight` and `--policy work-demo-enough`. See the I/O cases below. |
| Benchmarks | [benchmark](benchmarks/benchmark.hml) | Hash files in `.git`. [The Python version](benchmarks/benchmark.py) runs alongside Hiko via `bun scripts/bench.ts`. |
| SRE | [report_demo](sre/report_demo.hml), [cloudwatch_alarms](sre/cloudwatch_alarms.hml) | Print a local report or read live alarms. The latter requires the AWS extension, an SSO session and the `sre-cloudwatch` policy. |

## I/O limits

Each of these examples must fail under `--policy should-fail-io` with its four-byte
budget. The file readers use [a local fixture](limits/should_fail_io_fixture.txt).

- Streams: [should_fail_io_stdin](limits/should_fail_io_stdin.hml) (pipe in `abcdef`), [should_fail_io_stdout](limits/should_fail_io_stdout.hml).
- Files: [should_fail_io_read_file](limits/should_fail_io_read_file.hml), [should_fail_io_read_file_bytes](limits/should_fail_io_read_file_bytes.hml), [should_fail_io_write_file](limits/should_fail_io_write_file.hml).
- Discovery: [should_fail_io_glob](limits/should_fail_io_glob.hml), [should_fail_io_list_dir](limits/should_fail_io_list_dir.hml), [should_fail_io_walk_dir](limits/should_fail_io_walk_dir.hml).
