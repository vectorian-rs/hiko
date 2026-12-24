# HTTP status codes and bounded GET retries

**Proposal for review, not an available API.** Give scripts a checked status
and a way to retry a temporary failure without writing a loop. Keep retries
explicit: a caller that asks for one GET must not send a second one.

## What the script would say

```sml
import Http.Retry
import Std.Int
import Std.Result
import Std.Stdio

fun report (status, _, _) =
  status |> Int.to_string |> (fn code => $"HTTP {code}")

val _ =
  "https://news.ycombinator.com/"
    |> Retry.get 3
    |> Result.map report
    |> Result.unwrap_or "Request failed"
    |> Stdio.println
```

Three means **at most three requests**, including the first. A final 503 prints
`HTTP 503`. A request or timer error prints `Request failed`. The example
requires a policy for retries, not the existing single-GET example policy.

## A. Check the status once

Today [Http.Client](../../libraries/Http-v0.1.0/modules/Client.hml) returns an
[Int status, headers and body](../builtins/builtins.md#http) on a decoded response.
A 404 is a response, not a transport failure. Keep that distinction.

Add `Http.Status`. Use the existing [integer subranges](../language/numerics.md#integer-subranges)
to express [RFC 9110 §15](https://www.rfc-editor.org/rfc/rfc9110#section-15):

```sml
type StatusCode        = Int range 100 .. 599
type InformationalCode = Int range 100 .. 199
type SuccessCode       = Int range 200 .. 299
type RedirectionCode   = Int range 300 .. 399
type ClientErrorCode   = Int range 400 .. 499
type ServerErrorCode   = Int range 500 .. 599
```

Use the narrower types when a function accepts only one class. For example,
a handler for `ServerErrorCode` can accept 503 but not 404. Use a two-arm range
case to narrow a dynamic value. No new syntax or classification datatype is needed.

- Give `Status.of_int` the result type `Result(StatusCode, Int)`. Return the
  original integer on failure. Accept unregistered values such as 299.
- Add `Client.get_checked` as a single-attempt wrapper over `Client.get`. Narrow
  the first tuple field on success. Preserve headers, body and existing errors.
  Map an out-of-range response to `Client.Transport Client.Protocol`, not to
  a fabricated status. A malformed response can already fail in the transport.
- Keep existing signatures intact. Scalar widening does not guarantee that a
  changed result type works in every caller. Review migration of the other
  request variants separately. Do not change redirects, response shapes,
  interpolation or the VM representation.

### Reject HTTP errors only when asked

Follow [reqwest’s status rule](https://docs.rs/reqwest/latest/reqwest/struct.Response.html#method.error_for_status):
keep a decoded 404 or 503 in `Ok` by default. Add `Client.error_for_status` as
an optional step on the whole result. It never sends a request.

```sml
url |> Client.get |> Client.error_for_status
url |> Retry.get 3 |> Client.error_for_status
```

| Input | Output |
| --- | --- |
| `Ok response` with status 400–599 | `Err (Client.HttpStatus response)`, including the original status, headers and body |
| Any other `Ok response` | The same `Ok response`, including redirects |
| `Err cause` | `Err (Client.Upstream cause)` with the original typed failure |

Use a separate error type parameterized by the response and upstream error.
This keeps existing error matches intact and lets the client accept retry
errors without importing the retry module. Test both plain and checked status
fields before committing to one signature. If scalar widening inside the
tuple would be required, propose a separate checked adapter for review.
The adapter classifies responses; it does not validate the status range.

## B. Retry only when requested

Build `Http.Retry.get` on `Client.get_checked`. Put the attempt count first so the URL
can enter through a pipe. Use `type Attempts = Int range 1 .. 5`. Reject invalid
literals at compile time. Require a range check for a dynamic count before I/O.

| Outcome | Action while attempts remain |
| --- | --- |
| 408, 429, 502, 503 or 504 | Consider another GET after the delay below. |
| `Client.Transport Client.Connect` | Apply the same backoff without response headers. |
| Any other response, including 3xx, 404 and 501 | Return it unchanged. Never follow a redirect. |
| Any other client error | Stop. Do not guess from error text or retry TLS, protocol or decoding failures. |
| Cancellation, policy refusal or exhausted runtime budget | Preserve the terminal outcome. Never schedule another attempt. |

If requested, apply `Client.error_for_status` **after** the retry loop. A 503 followed by a
200 yields `Ok` even with the adapter. On exhaustion, return the **last**
outcome without sleeping. Keep the checked
response tuple in `Ok`. Distinguish request failures from timer failures with
`Retry.Error` constructors `Request of Client.Error` and `Wait of Time.Error`.
Do not treat every 5xx as temporary or replay arbitrary request bodies.

### Delay and limits

1. After each retryable failure, double the previous base delay. Start at
   250 ms. The four possible base waits are 250, 500, 1000 and 2000 ms.
2. For a response with [Retry-After](https://www.rfc-editor.org/rfc/rfc9110#section-10.2.3),
   use the larger of the server delay in seconds and the base delay.
   If the wait exceeds 2000 ms, return the response instead of retrying early.
   Also stop for duplicate, malformed, overflowing or HTTP-date values. This
   first version needs no wall clock. Parse decimal seconds with checked arithmetic.
3. Use [Time.sleep](../../libraries/Std-v0.1.0/modules/Time.hml) with `Time.from_ms`.
   A failed wait ends the operation. Do not busy-wait. Recheck cancellation
   before dispatch. Never overlap attempts.

The maximum requested sleep is 8000 ms across four waits, not a deadline for
all network activity. [HTTP timeouts](../architecture/execution-bounds.md#per-operation-io-limits)
apply per attempt. A fixed schedule can synchronize many clients. Defer jitter
and fleet-wide retry policies; do not silently require randomness.

Keep timer dependencies in the retry module. Require the existing HTTP GET and
sleep grants for retrying scripts. Do not widen single-GET policies. Reapply
host checks and [resource accounting](../builtins/accounting-matrix.md) on every
attempt. Never reset shared limits or refund bytes already consumed. If the
library cannot preserve those guarantees, stop and review the runtime boundary.

## Delivery and acceptance

Ship A before B in separate approved changes. For each, update the package
manifest, hashes, public inventory, generated reference, examples and policy
fixtures. Use local fixtures, a recording transport and a controlled timer.
Do not contact a public server or depend on elapsed wall time in tests.

| Check | Required evidence |
| --- | --- |
| A: ranges | Accept both ends of each class. Reject adjacent values outside that class. Reject 99 and 600 as statuses. Check literal errors and dynamic narrowing. |
| A: compatibility | Check the inferred tuple field, not just a call accepting Int. Preserve 299, 404 and 599 with headers and body. Run existing clients without timer grants. |
| A: status adapter | Check 399, 400, 499, 500, 599 and an upstream error. Verify that only 400–599 change from `Ok` to `Err` and that all response fields survive. |
| B: composition | Check both pipelines above. Three 503s leave the last response in `Ok` without the adapter and in `Err (Client.HttpStatus response)` with it. Verify a timer failure stays distinguishable. |
| B: recovery | For 503 → 502 → 200, record three GETs and waits of 250 and 500 ms. For a connection failure then 200, record one wait. |
| B: bounds | One attempt never sleeps. Five 503s produce four waits and return the fifth response. Reject counts 0 and 6. Check a final transport error and a timer error separately. |
| B: server advice | A first 429 with `Retry-After: 1` waits 1000 ms. Test zero, the cap, above-cap, duplicate, malformed, overflow and date values. |
| B: refusal | Check every decision row. Deny GET before dispatch. Deny sleep before waiting. Cancel during backoff and during I/O. Verify no later dispatch, even after late completion. |
| B: budgets | Run synchronous and threaded fixtures. Exhaust the shared byte budget across attempts. Verify charges, terminal refusal and no further request. |
