# Native extension resource contracts

**Original design.** [#334](https://github.com/vectorian-rs/hiko/pull/334) implemented native
extension admission. Check [native host authority](../architecture/extensions.md#native-host-authority)
and [execution bounds](../architecture/execution-bounds.md) for current limits, not this proposal.

A native operation could read a large response, decode it and return a single Boolean.
A small result would tell us nothing about the bytes read, temporary storage or work done.
Likewise, a handle limit counts objects, not the memory each object retains. Check each
resource at the point where the operation can still refuse it.

## What the host can verify

The existing [extension interface](../../crates/hiko-vm/src/extension.rs) distinguishes
synchronous functions from asynchronous jobs. An `AsyncJob` is a closure with no arguments;
its signature alone promises neither a deadline nor cancellation. The
[I/O result types](../../crates/hiko-vm/src/io_backend.rs) distinguish an estimate from a
completed byte count. Neither a type signature nor a grant is a resource bound.

For each builtin, identify what the VM enforces, what the trusted extension enforces,
and what remains unknown. Reject a claim of bounded execution if a required bound is
unknown. This is a review of trusted Rust, not a sandbox for arbitrary native code.

## Proposed obligations

| Resource | What the extension author must specify |
|---|---|
| Authority | Which grant permits the operation and how denial prevents side effects. Include retries and redirects. |
| CPU and stack | What bounds each uninterrupted step, including parsing, conversion and cleanup. State the work unit and depth limit. |
| Memory | Separate temporary buffers, decoded data, retained native state and VM results. Check size arithmetic and reserve capacity before use. |
| I/O | Bound request and response bytes, including partial transfers on failure. Give the deadline and how retries share the budget. |
| Handles and concurrency | Name the owner, sharing rules, maximum outstanding jobs and release point for each resource. |
| Cancellation | Distinguish a job never started from a running job and a late completion. Stopping delivery does not prove that native work stopped. |
| Results and failures | Validate the promised type before exposing a result. Keep ordinary service errors separate from denial, exhaustion, cancellation and invariant failures. |

## How to test a contract

Start with the [existing test extension](../../crates/hiko-vm/tests/extension.rs), not a live
service. Use a fake transport, counters and barriers so that tests control completion order.
Run applicable cases inline and under the threaded runtime.

1. Deny the operation. The transport must record zero requests.
2. Set a four-byte transfer budget. Accept exactly four bytes. Refuse a request for a
   fifth byte before transferring it. If the transport fails after three bytes, retain
   the charge for three even if no value is delivered.
3. Keep the input within its limit but declare decoded storage above its own limit.
   Refuse before reserving that storage. Repeat with an overflowing size calculation.
4. At a per-kind limit of one, reject a second handle. Once the first is released,
   admit another. Track retained native state separately if a job still owns it.
5. Cancel before dispatch, during execution and after completion but before delivery.
   Check for no stale result, no double release and no refund of completed work.
6. Return a native value of the wrong type and an ordinary service error separately.
   Only the latter may become a recoverable library outcome.

Before implementation, decide how a job receives a budget and reports partial progress,
and what to do when a dependency cannot enforce a bound. Keep service-specific errors in
[#281](https://github.com/vectorian-rs/hiko/issues/281).
