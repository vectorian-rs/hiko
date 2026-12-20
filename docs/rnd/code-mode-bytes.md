# Code Mode without a shell: reading bytes

Research on macOS and Linux, not a new API. **An agent can already inspect a
binary file without an execution grant, even in a build without `builtin-exec`.**
Two questions remain: can a strict program ask for just that access, and can it
read a small region of a file larger than its read budget?

Keep the [agent scripting](agent-scripting.md) boundary: the host selects policy
and supplies trusted libraries; the agent supplies a typed program. Unlike the
command-wrapper example there, assume no shell or external utilities exist.
Do not replace a shell string with an argument vector to a subprocess. A file
read needs neither. `IFS`, glob expansion and option parsing have no role.
Hiko source still has string escapes, so prefer passing values through to the
next operation over generating another piece of source.

## Reproduce the baseline

From the repository root with Rust 1.99.1 and the locked dependencies:

```sh
cargo +1.99.1 test --locked -p hiko-cli --test code_mode_bytes \
  --no-default-features \
  --features cli-lock,builtin-filesystem,builtin-path,builtin-bytes,builtin-stdio
```

Expect `test inspect_binary_with_only_one_filesystem_grant ... ok`, not zero
selected tests. Also run without the two feature flags, then with just
`--all-features`. Those two builds include execution support but the test
never grants it. See [Cargo features vs permissions](../builtins/builtin-domains.md#two-tier-gate-model).

The [CLI test](../../crates/hiko-cli/tests/code_mode_bytes.rs) launches the CLI
directly with a private project and pinned local Std cache. The Hiko program
selects `read_bytes` from `Std.Filesystem` and reads `"-a $b;*.bin"` relative
to the granted directory. The leading dash, space, dollar sign, semicolon and
asterisk are filename data. No command parser or character encoding is needed
to read the **contents**:

| Offset | Hex | Independent check |
|---:|---|---|
| 0 | `00` | Byte zero survives; it does not terminate the data. |
| 1 | `ff` | Byte 255 survives. Decoding the entire buffer reports `Bytes.InvalidUtf8` at 1. |
| 2–3 | `c3 a9` | Decoding just `Bytes.slice 2 2 data` gives `é`. |
| 4–5 | `0d 0a` | CR and LF remain separate. Total length is six bytes. |

Hold the byte operations and `stdio.println` constant. Vary only the
filesystem grant, read limit, checking mode or directory entry:

| Probe | Expected observation |
|---|---|
| No filesystem grant | `run` rejects `read_file_bytes` at invocation. |
| `read_bytes` under `input`, `max_file_read_bytes = 5` | Terminal limit error, not a five-byte value. |
| Same with 6, then 7 | Each `run` prints exactly `binary OK` and LF. |
| Same with 7, `check --strict` | Reports at least the disabled `write_file`; no program runs. |
| Same ordinary run, entry now links outside `input` | Terminal read refusal, not the contents of the sibling file. |

All refusals must exit 1 with empty stdout. Compare [filesystem outcomes](../language/error-handling.md#filesystem-outcomes)
with [explicit decoding](../language/error-handling.md#text-from-outside-the-program).
The test checks observable outcomes, not system calls or isolation of the CLI
itself. In particular, `cli-lock` includes HTTP loader support. A deployed
host must control source resolution, caches, native code and OS isolation
separately. Do not let a submitted project choose its own policy or providers.

## Why a selective import isn't a strict read-only interface

`import Std.Filesystem (read_bytes)` selects a **name**, not which function
bodies the compiler emits. [Strict checking](../../crates/hiko-cli/src/strict.rs)
examines global reads in main and all compiled functions. The current
[Filesystem module](../../libraries/Std-v0.1.0/modules/Filesystem.hml) also
imports operations such as writing and removal. The program does not attempt
a write. Nor is `write_file` necessarily the only diagnostic: Bytes and Stdio
have unused peers too. This is the [documented rule](../builtins/builtin-audit.md#naming-and-availability),
not evidence that the read operation needs write access.

First try a narrow Std reader with a correspondingly narrow **internal**
bridge. Wrapping the existing broad import in another module would retain
its bodies. Start with a read-only program returning a value to the host,
without Stdio. Add decoding and output separately to expose each extra
requirement. Keep raw aliases private, keep strict checks intact and never
add unused grants. A narrower binary build alone does not solve this problem.

## Why slicing is not a range read

[Filesystem.read_bytes](../builtins/builtins.md#file-system) returns
`Result.Result(Bytes, Filesystem.Error)`. [Bytes.slice](../../libraries/Std-v0.1.0/modules/Bytes.hml)
requires a buffer that already exists. The five-byte refusal above happens
before the program can extract even two bytes. Raising the limit to the file
size defeats the point of bounding a header inspection.

The [VM reader](../../crates/hiko-vm/src/builtins/filesystem.rs) and
[counted native read](../../crates/hiko-std-native/src/io.rs) implement the
[per-read and cumulative limits](../architecture/execution-bounds.md#per-operation-io-limits).
Whole-file overflow can consume a probe byte. A range must **not** probe one
byte past the requested end just to find out whether more data exists.

### Proposed experiment: one exact positional read

For a first comparison, keep today's `String` paths. Proposed signature,
not usable in Hiko today:

```text
read_exact_at : {path: String, offset: Natural, count: Natural}
             -> Result.Result(Bytes, ReadError)
```

- Interpret `[offset, offset + count)` in bytes from the beginning. Check
  arithmetic and host offset bounds before use. Reject over-budget requests
  before allocating or reading. No implicit truncation, decoding or padding.
- Authorize under a host-selected root, even for zero bytes. A zero count
  succeeds with empty bytes at any representable offset on an authorized,
  readable regular file. Do not use this as an existence test without a grant.
- Preserve [rooted lookup](../../crates/hiko-std-native/src/filesystem.rs) and
  check the opened object, not just its name. Prove that special files cannot
  block open or trigger device reads before enabling this on untrusted trees.
- Try Unix `FileExt::read_at` on one descriptor. Handle short reads, interrupted
  calls and cancellation. For positive counts return exactly `count` bytes or
  a typed error; on early EOF report the count received, not a partial buffer.
  Policy and budget refusals remain terminal. Do not silently retry by path.
- Charge bytes actually consumed even on EOF, error or cancellation. Reserve
  against shared budgets before dispatch; settle once, including late completion.
  Bound work, outstanding reads, memory and output independently. Many tiny
  requests must not evade cumulative limits.
- One descriptor avoids reopening a replaced path mid-request. It does not
  freeze a file under concurrent writes. Require a host snapshot for a
  consistent multi-read view, or explicitly document a live view.

A range limit is **not** a confidentiality boundary. Repeated reads can piece
together a whole file. Decide whether to reuse the existing read grant or add
an explicit operation before implementation. If only a header may be seen,
have the host expose a bounded view and enforce its interval on every read.

### What would justify shipping it?

Generate files of 16, 32 and 64 bytes with a known 16-byte header containing
invalid UTF-8. Give the larger files a distinct 16-byte trailer. Use the
original fixture bytes as the oracle, not the implementation under test.

1. With a 16-byte per-read limit, compare whole-file read plus slice against
   the prototype. Both should return the header at size 16; only the prototype
   should succeed on larger files. Ask it for 16 bytes at `size - 16` (exact
   tail) and at `size - 15` (early EOF after 15 bytes).
2. Repeat on a large sparse regular file, instrumenting requested offsets and
   bytes transferred. Reject a prototype that reads or skips a prefix, reads
   past the interval, or allocates according to the whole file size.
3. Test missing and denied paths, symlink escape, truncation during a read,
   exact EOF, zero count, overflow, exhausted shared quota and cancellation.
   Compare returned bytes, terminal vs typed failures, debits and cleanup on
   macOS and Linux. A passing result alone does not prove bounded work.

This is a test plan, not range-read results. Costs, allocation behavior,
speedups and agent accuracy are **unmeasured**.

## Later PRs, in order

1. **Lossless directory entries.** Binary content does not solve filename
   encoding. Today reads take `String`; listings can report `InvalidPathEncoding`.
   Pass an opaque native name from listing to read without decoding or joining
   display strings. Recheck root access on use. Test non-UTF-8 names where
   supported, embedded newlines and distinct names with the same lossy display.
2. **Source inspection.** Build one-based inclusive line ranges on byte offsets.
   Specify LF, CRLF and final unterminated lines. Retain original byte spans;
   validate UTF-8 across chunk boundaries, not one chunk at a time. Return
   bounded matches with explicit literal, regex or byte search, not terminal output.
3. **Cross-turn data.** Return summaries to the model. If retaining immutable
   bytes, scope references to a session, meter storage and define expiration
   and revocation. A fresh sandbox must not inherit descriptors or grants.
   Revoking file access alone cannot retract a snapshot already delivered.

Keep these decisions independent of string syntax and of whether a session
can persist typed helpers. None requires generating source or dynamic `eval`.
