# Resource accounting audit

Use the [audit report format](index.md#audit-reports). Choose one operation and
one limit at a time. Compare the [execution bounds](../architecture/execution-bounds.md)
with the [builtin accounting matrix](../builtins/accounting-matrix.md).

1. Identify the unit, limit, owner and lifetime: per operation, process or
   process tree. Distinguish VM work, host work, heap bytes, I/O bytes and live
   resources. Name what the meter does **not** cover, including native storage
   outside the accounted heap. Do not infer a CPU or RSS ceiling.
2. Trace admission, reservation, work, delivery and release. Separate measured
   transfers from estimates. For a partial transfer, what was consumed? Which
   unused bytes are provably refundable? A lost waiter is not proof of no work.
3. Use bounded fixtures with known demand. Hold other limits clear and exercise
   one unit below, at and above the boundary. Compare success, typed operational
   failure and terminal refusal. Inspect the counters as well as the result.
4. Where applicable, repeat with siblings sharing a budget. Use a handshake to
   cancel before dispatch and after registration. Complete the job late. Check
   for double charges, premature release, leaks and resumption after cancellation.
   For growing inputs, compare measured work at n, 2n and 4n.

Report an accounting ledger: path, configured limit, initial balance, reserved,
consumed, refunded or still held, final balance and outcome. Explain differences
against the documented unit. Mark inaccessible counters unknown, not zero.
