# Replay a single S1 benchmark pair

This opt-in Hiko tool compares A and B for one scalar local_tuple workload,
engine, round and block. **Descriptive only:** no threshold, pooling or win.
The [S1 example](https://github.com/vectorian-rs/hiko/issues/397#issuecomment-7887837289)
is synthetic. Identity matching is not build, host or digest attestation.

## Offline replay

From the repository root, with the locked Cargo dependencies cached:

```sh
cargo +1.99.1 build --locked --offline --release -p hiko-cli --features builtin-json,builtin-json-reader
h=$PWD/target/release/hiko-cli
```

Use the installed, pinned Std cache. For a fresh checkout, this one-time
**offline** setup uses b3sum to name cache entries from the bundled sources.
The compiler checks their contents against the existing lockfile.

```sh
mkdir -p .hiko-cache
for m in Filesystem Int Json JsonReader List Option Ordering Result Stdio String System; do
  f=Std-v0.1.0/modules/$m.hml
  url=$(printf %s "http://127.0.0.1:8000/$f" | b3sum --no-names)
  cp "libraries/$f" ".hiko-cache/$url-$(b3sum --no-names "libraries/$f").hml"
done
```

Only Hiko is needed to generate reports. Use ordinary run, not strict
whole-import checking: the policy intentionally denies unused wrappers
such as Json.parse. Stage an immutable input set under
`results/` in a fresh directory. The working directory determines the read
root. Use a fresh writable capture for each format; never redirect over an input.

```sh
tool=$PWD/benchmarks/report
work=$(mktemp -d)
cp -R "$tool/fixtures/full" "$work/results"
cd "$work"
for format in json md svg; do
  printf '%s' "$format" > results/format
  "$h" run --config "$tool/report.toml" --policy replay "$tool/report.hml" > "$format.tmp" ||
    { rm -f "$format.tmp"; break; }
done
```

Apply an external 120 s deadline. Exit 0 alone proves neither delivery nor a
performance result. Before renaming or publishing any capture, validate the
complete file against the frozen inputs: check the format, label, all planned
sizes and metrics (see the example values below). On failure or nonzero exit,
inspect stderr and discard the temporary output. Restore the frozen set rather
than changing expectations to match a failed run.

## Contract

Freeze `expected.json` **before** collecting results. Follow the [full
example](fixtures/full/expected.json): shared experiment, plan, runner,
host, attempt, pair, order, build settings, policy, workload (including
ordered sizes) and timing protocol. A and B each pin a revision, nonce and
binary hash per invocation. Feature hashes are shared by mode. Timing excludes
heap metrics; counters require them. The modes must therefore have distinct
feature hashes and distinct binaries on each side. For planned
time only set counter_features_hash and both counters slots to null.
Read A-time.json and B-time.json and, only when planned, A-counters.json
and B-counters.json. No directory enumeration or discovery by success.
Supply only the planned files; extra files outside these slots are ignored.

Each JSON file is a single UTF-8 document up to 1 MiB. All fields required,
order independent, no duplicate or unknown keys. 1–32 increasing sizes,
0–10 warmups and 1–101 samples per timing row, one iteration. Counters use
one observation and no warmups. Each preflight, warmup and result must equal
size. Raw integers 0 through 9007199254740991, elapsed strictly positive.
Labels are printable ASCII up to 80 bytes, separate from workload ID.

Timing is ns/batch. Sort each row independently. Median is the midpoint
of the two central values (same value twice for odd counts); nearest-rank
p95 uses one-based rank ceil(0.95 n). GC allocations count objects per batch,
not bytes or peaks. Missing counters are unavailable, never zero.
Report signed B−A and reduced B/A (null if A is zero). Derived integers are
decimal strings; median2 and its delta use half-ns units. The example has
120 → 96 ns median (−24, 4/5), 130 → 104 ns p95 and 1 → 1 objects.
In hiko.comparison v1 each ratio is [numerator, denominator] or null;
allocations itself is null for time-only plans. The SVG uses a separate
zero-based scale per metric. Close sizes can share pixels; use the table
or JSON for exact values.

## Verification

From the repository root after the release build, run
`bun test benchmarks/report/replay.test.ts` with b3sum, Bash and xmllint installed.
The [policy](replay.policy.toml) limits aggregate I/O to 16 MiB, VM and host
work to 100 million units each, heap to 500000 slots, accounted memory to
64 MiB and live host resources to four. These are not CPU or RSS limits.
