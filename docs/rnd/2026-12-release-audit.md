# Hiko 0.8 audit, 19 December 2026

**This is not release sign-off.** See the [later fixes](index.md#implemented)
for the disposition of these findings. The observations below are historical.

The default macOS CI job on
[main 92a39f7](https://github.com/vectorian-rs/hiko/commit/92a39f7) failed.
The proposed naming migration also misses a public type. Fix the test evidence
and reconcile the migration before freezing the library.

Scope: Darwin arm64, Rust 1.99.1, debug default CLI unless noted. Temporary
project with copied manifest, lock, policies and seeded cache. Source comparison
only for [#375 at 657acc3](https://github.com/vectorian-rs/hiko/commit/657acc35f205c22b5ab4792d84cfe73dc968957e),
not an integrated build. No live services, runtime changes or release actions.

## What needs a decision

1. **High: the I/O test can lose the child diagnostic.** In the
   [failed run](https://github.com/vectorian-rs/hiko/actions/runs/50540957364),
   [run_in](../../crates/hiko-cli/tests/examples.rs) panicked at line 90 on
   `BrokenPipe` (OS 32) writing stdin, before collecting output. The suite sends
   six bytes even to non-readers. This is not a failed glob assertion or proof
   of a VM defect. The log does not identify the subcase. Send bytes only for
   stdin consumers, collect status and stderr even on write failure, and retain
   exact quota assertions. Repeat with parallel macOS tests. The local serial
   pass below does not clear CI.
2. **High: [#312 rev 2](https://github.com/vectorian-rs/hiko/issues/312) lists
   six exports, but seven modules expose T.** In addition to Int32, Word32,
   Float32, Random, Fiber and Bytes, [Dict](../../libraries/Std-v0.1.0/modules/Dict.hml)
   exposes a transparent alias. The following strict consumer ran; replacing
   `Dict.T` with `Dict.Dict` failed with “unknown type constructor”.

   ```sml
   import Std.Dict
   import Std.Testing
   val a : Dict.T(Int) = Dict.from_list [("x",1),("x",2)]
   val b = Dict.from_list [("x",2)]
   val _ = Testing.equal (Dict.to_list a) (Dict.to_list b) "last wins"
   ```

   Refresh the plan after #375. Its opaque Set exposes Set, but its body uses
   `Dict.T(Unit)`. Decide the descriptive dictionary name with the maintainer;
   cover annotations, selective imports, Set, generated references and pins in
   the same migration. Reject old spellings after cutover. No representation
   change is implied.
3. **Medium: partial builds fail before policy matters.** Reproduced
   [#261](https://github.com/vectorian-rs/hiko/issues/261): the conversion-only
   test fails on Int import because `abs_int` requires builtin-math. Decide the
   supported feature contract and test import plus invocation. Broader runtime
   grants cannot repair an omitted native builtin.
4. **Medium: strict denial highlights unrelated source.** Ordinary
   `hiko check --policy core examples/filesystem/glob_walk.hml` passes.
   Add `--strict`: the read_file denial is correct, but starts at 1:62 in a
   comment. Trace [scan_chunk_globals](../../crates/hiko-cli/src/strict.rs)
   through diagnostic source selection. Test the file identity and range,
   not just the capability name. Show the real imported site or the import,
   not an unrelated line. This is not an authorization bypass.

## Public API and ten scripting tasks

Inventory: count `*.hml` under `libraries/Std-v0.1.0/modules` at each revision
with `git ls-tree -r --name-only`. Compare `type T` declarations by module,
not occurrence (signatures repeat names). 33 modules became 34; 13 existing
sources differ and Set is new. This is a naming sweep and a sample of behavior,
not a test of every exported function.

- Dict.insert takes key, value, dictionary; Set.insert takes key, set. Both
  support a partially applied update. List.foldl callbacks instead take an
  accumulator/element pair. Use these conventions in examples, not a blanket
  tuple rewrite. Dict.fold uses to_list; relative cost **unmeasured**.
- Option.flat_map_option and Result.bind have different names for sequencing.
  Result already supplies map_err, traverse and validate_both. Show absence,
  first failure and accumulated validation side by side before adding helpers.
- #375 takes Natural at List.nth/take/drop and Time.from_ms rather than a raw
  count; from_s still checks overflow. Show the validation boundary, not just
  successful literals. Time.diff takes later first; elapsed takes earlier
  first on both revisions. Document order with distinct endpoints. These are
  migration and usability concerns, not demonstrated arithmetic defects.

Use [example prerequisites](../../examples/README.md), then `hiko check` and
`hiko run` with `--strict --policy core` unless noted. Paths below are relative
to examples; LD means language-design. Assertions are the expected outputs.

| Task | Observed result and limit |
| --- | --- |
| JSON transformation | LD/data/json.hml: default lacks builtin-json. Rebuilt with `cargo build --locked --offline -p hiko-cli --features builtin-json`. Passed zero, negative, missing and wrong-type assertions. Extracts a field; None merges different failures. |
| CSV aggregation | LD/data/csv.hml and aggregation.hml passed quoting and extrema including empty input separately. No CSV reader or end-to-end aggregate tested. |
| Configuration | LD/configuration/validation.hml passed equal, inverted and negative limits. Typed errors retain rejected inputs. |
| Recursive inspection | filesystem/glob_walk.hml ran under software-developer-role in a temporary tree. Its panic wrapper drops the cause. See strict denial above. |
| Concurrent HTTP | http/http_client_test.hml printed three mock 200s in ordinary core mode. Replaced its display driver with Fiber.both over two mock fetches; ordered pair passed in ordinary core and strict software-developer-role. Strict core rejects even the unused live binding. No network or overlap measurement. |
| Pagination | LD/algorithms/pagination.hml passed zero-size rejection, partial and past-end cases including maximum Int. No remote cursor tested. |
| CLI input | `import Std.System` then `val xs = System.args ()` gave “unbound variable” at 2:10. No argv accessor found in Std. Exec.run arguments go to a child. Document supported input channels before proposing argv. |
| Reporting | sre/report_demo.hml printed one critical row and 2. That is text, not the process exit status. |
| Dataset comparison | Dict consumer above passed duplicate replacement and equality of ordered lists. Candidate Set has contains and to_list; no Set execution. |
| Retry | Disposable countdown retried Err until one attempt remained. Two attempts returned Ok 7 on recovery and Err 1 on exhaustion. No clock, backoff or cancellation. Require a positive count for a reusable version. |

To reproduce the concurrent control, add `import Std.Fiber` and `import Std.Testing`
to the HTTP example. Keep the definitions through `live`, then replace the driver:

```sml
val _ = case Fiber.both (fn () => fetch mock "a", fn () => fetch mock "b") of
    Result.Ok (("a",200,_),("b",200,_)) => ()
  | _ => Testing.fail "order"
```

The retry control was independent of HTTP:

```sml
import Std.Result (Ok, Err)
import Std.Testing
fun retry f n = case f n of
    Ok x => Ok x
  | Err e => if n <= 1 then Err e else retry f (n-1)
val _ = Testing.equal (retry (fn n => if n = 1 then Ok 7 else Err 9) 2) (Ok 7) "success"
val _ = Testing.equal (retry (fn n => Err n) 2) (Err 1) "last error"
```

## Architecture, language and design intent

The [design outline](../project/whitepaper.md) says “Recoverable failure is data”
and “Host authority stays in the host”. Both are implemented in the sampled
paths. A missing parent under an allowed filesystem root returned Err; an
escape was terminal. A script that ignores the Result can still exit 0.
These observations do not establish native provider isolation. The design
outline distinguishes intent from current behavior; no wording change needed.

The Dict negative control fails in type checking. For well-typed source the
compiler emits builtin references; strict checking scans bytecode against the
configured VM surface. Ordinary execution still needs registered builtins.
The filesystem facade supplies neither linkage nor a grant. Fiber.both tests
ordered delivery, not completion order. This samples language, bytecode,
execution, authority and library boundaries; malformed bytecode, alternate
backends, ABI compatibility and scheduling equivalence were not verified.

## Authority and resource probes

In a temporary project, run without strict scanning. Enable only write_text
with `folders = ["allowed"]` and println for observing results. Create sibling
directories allowed and denied. Call `Filesystem.write_text path "ok"`.

| Policy and guest path | Expected and observed | Filesystem effect |
| --- | --- | --- |
| core, out | write_file not registered | no write |
| narrow, out | Ok, relative to granted root | allowed/out, two bytes |
| narrow, denied/out | Err, missing subdirectory inside root | no file |
| narrow, ../denied/out | terminal parent-component refusal | denied/out absent |

For `hiko run --policy should-fail-io` use `import Std.Stdio` followed by
`val _ = Stdio.println "abc"`. [VM output](../../crates/hiko-vm/src/vm/builtins.rs)
charges displayed bytes including newline before the sink. Starting with four
bytes in each fresh process, “ab” and “abc” emitted three and four bytes
(inferred remaining one and zero). “abcd” emitted nothing: 0 used + 5 requested.
After “abc”, printing the empty string failed: 4 used + 1 requested. Internal
reservation, refund and post-refusal counters unknown. Strict checking instead
rejects the ungranted print peer. No sibling, partial-transfer, provider or
cancellation claims from this synchronous sample.

## Performance control

Does doubling the tuple-loop input preserve incremental VM work per element?
Default debug build, single VM, [local tuple fixture](../../tests/calls/local_tuple.hml):

```text
hiko disasm --calls tests/calls/local_tuple.hml
probe/loop: TailCallSelf path=self argc=1 tuple_arg=yes
hiko probe --config hiko.toml --policy benchmark --sizes 64,128,256 tests/calls/local_tuple.hml
size=64 work=1048 allocs=n/a
size=128 work=2072 allocs=n/a
size=256 work=4120 allocs=n/a
```

Both intervals add 16 work units per element. No time, heap or Std performance
conclusion. A Dict.fold comparison needs its own equivalent-result fixture.

## Release rehearsal, documentation and maintenance

```sh
cargo +1.99.1 test --locked --offline -p hiko-cli --test offline_compilation --test project_boundary --test examples -- --test-threads=1
cargo +1.99.1 test --locked --offline -p hiko-vm test_thread_pool_fails_request_whose_deadline_passes_in_queue --lib
cargo +1.99.1 test -p hiko-vm --no-default-features --features builtin-convert --test stdlib thin_conversions_need_only_the_invoked_policy_leaf --locked --offline
```

- CLI: 3 offline, 24 boundary and 19 example tests passed. The
  [offline fixture](../../crates/hiko-cli/tests/offline_compilation.rs) uses
  loopback install, missing and corrupt cache repair with unchanged pins, then
  stops the registry. It checks embedded source, not a relocated binary run.
  The [imports guide](../language/imports.md) distinguishes install from check;
  the examples guide correctly calls out the extra JSON feature.
- One local queued-deadline pass does not resolve [#268](https://github.com/vectorian-rs/hiko/issues/268).
  The partial-feature command failed as above. Main CI passed lint, syntax,
  providers, both Linux profiles and macOS all-features, not macOS default.
- **0.8:** resolve the four findings or record explicit dispositions. Serialize
  package and pin updates after #375. Preserve the uncommitted #369 reverse
  traversal checks for separate review; Kani not rerun. The CLI manifest says
  0.8.0, [changelog](../../CHANGELOG.md) has both Unreleased and 0.8.0, and the
  latest observed tag is v0.7.0. Reconcile migration notes, test a relocated
  sealed binary without sources and rerun CI at the release head. No automatic bump.
- **0.9:** test a no-live-import HTTP example, paired Option/Result examples,
  and end-to-end CSV and pagination tasks. Evaluate explicit sibling imports
  separately in [#382](https://github.com/vectorian-rs/hiko/issues/382).
- **1.0:** decide what stays compatible across syntax, public types, CLI errors,
  package metadata, policy, bytecode and embedding. Require old-consumer tests
  for each promise. Do not treat proposals or mock task scores as guarantees.
