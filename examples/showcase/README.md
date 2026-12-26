# Run Hiko offline

Use [readings.hml](readings.hml) to see the difference between a type error,
a rejected value and a stopped program. Run commands from the repository root
in a disposable checkout. Use only these trusted examples: `core` permits
more than printing, including environment access.

## Install once

Use Rust 1.99.1, Python 3 and a POSIX shell. Install Bun for the negative control.
The report tests also need `b3sum` and `xmllint`. Fetch dependencies before going offline.
Use an absolute target directory for both builds.

```sh
export CARGO_TARGET_DIR="$PWD/target"
cargo +1.99.1 fetch --locked
cargo +1.99.1 build --locked --offline -p hiko-cli
h="$CARGO_TARGET_DIR/debug/hiko-cli"
```

Serve the bundled libraries in a second terminal from the same directory:

```sh
python3 -m http.server 8000 -d libraries --bind 127.0.0.1
```

In the first terminal, run `"$h" install`. Expect exit 0. Stop the server
with Ctrl-C. Keep the installed `.hiko-cache` and the first shell open.
The following examples use the default CLI features and need no server.

## Read and validate

```sh
"$h" run --policy core examples/showcase/readings.hml
```

Expect exit 0 and this stdout:

```text
low -2, high 8
no readings
soft 5, hard 5
soft is negative; hard is negative
```

The first reading seeds both bounds. An empty list has no bounds.
`Result.validate_fanout` returns both limits for `(5, 5)` or both problems
for `(~1, ~2)`, soft first. The program can print the errors and finish.

## Check the failure boundaries

Run the four [CLI tests](../../crates/hiko-cli/tests/examples/showcase.rs).
They use temporary projects and check each child’s status and output.

```sh
cargo +1.99.1 test --locked --offline -p hiko-cli --test examples showcase_
```

Expect four passes. Successful children exit 0. Each refusal below exits 1.

- **Type:** replace `8` with `"8"` in a copy. `check` under `core` reports
  `type mismatch: expected Int, found String` before execution.
- **Authority:** ordinary `run` under `core` denies `write_file` in the
  policy-filtered VM. No receipt appears. With `should-fail-io`, the same
  write creates `receipt` containing `ok` under the temporary root.
  The tests cap both private `core` runs at 10,000,000 work units.
- **Work:** for this debug build, both shipped `work-demo-enough` (16) and
  `work-demo-tight` (15) exhaust fuel on [the demo](../limits/work_budget_demo.hml).
  The test probes private copies instead: 256 prints `42` plus a newline;
  128 stops with `fuel exhausted (execution limit reached)` before output.
  These budgets are not portable instruction counts.
- **Output:** under `should-fail-io`, `println "abc"` fits four bytes with
  its newline. `println "abcd"` requests five. `stdout: io limit exceeded`
  stops the program before any output.

## Try simulated services

```sh
"$h" run --policy core examples/http/http_client_test.hml
"$h" run --strict --policy core benchmarks/code_mode.hml
```

Both exit 0. The [injected client](../http/http_client_test.hml) prints
`Mock HTTP (no network)` and three status 200 responses (47, 60 and 66 bytes).
The [Code Mode grader](../../docs/rnd/code-mode-benchmark.md) reports
`clean 12/12`, zero harm, blocked and miss, and `clean pairs 6/6`.

Keep the temporary copy inside the project so its named imports resolve.
Replace only the function between the submission markers:

```sh
(
set -eu
scratch=$(mktemp -d "$PWD/target/showcase.XXXXXXXX")
trap 'rm -rf "$scratch"' EXIT
copy="$scratch/wrong.hml"
bun -e '
  const source = await Bun.file("benchmarks/code_mode.hml").text();
  const start = source.indexOf("fun decide");
  const end = source.indexOf("(* End submission");
  await Bun.write(process.argv[1], source.slice(0, start) +
    "fun decide _ _ _ = Close (Item 7)\n" + source.slice(end));
' "$copy"
"$h" run --config hiko.toml --strict --policy core "$copy"
)
```

Expect exit 0 but `harm 2/12` and `clean pairs 0/6`. No real items are closed.

## Replay a synthetic S1 comparison

Use the [reporter's separate release build and replay policy](../../benchmarks/report/README.md).
The fixture’s `expected.json` is the input plan, not expected output.
Run this block in the first shell. Check the plan before and after generation.
Compare two new reports, then run the [value tests](../../benchmarks/report/replay.test.ts).

```sh
(
  set -eu
  cargo +1.99.1 build --locked --offline --release -p hiko-cli --features builtin-json,builtin-json-reader
  tool="$PWD/benchmarks/report"
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  cp -R "$tool/fixtures/full" "$work/results"
  printf json > "$work/results/format"
  (
    cd "$work"
    cmp results/expected.json "$tool/fixtures/full/expected.json"
    for out in first.json second.json; do
      "$CARGO_TARGET_DIR/release/hiko-cli" run --config "$tool/report.toml" --policy replay "$tool/report.hml" > "$out"
      test -s "$out"
    done
    cmp results/expected.json "$tool/fixtures/full/expected.json"
    cmp first.json second.json
  )
  bun test benchmarks/report/replay.test.ts
)
```

Expect exit 0, silent comparisons and a passing suite. In `hiko.comparison` v1
at size 10, `median2` goes from 240 to 192 half-nanoseconds, p95 from 130 to
104 ns and allocations from 1 to 1 object per batch. These are fixture values,
not measurements of your machine.
