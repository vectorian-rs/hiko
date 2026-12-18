# Checking the persistent dictionary

There are two different guarantees. Lean proves properties of a mathematical
model for every valid input tree. Kani checks the [Rust implementation](../../crates/hiko-dict/src/lib.rs)
on the bounded inputs below. **There is no proof that Rust refines the model.**
Neither tool runs during ordinary Cargo builds or requires a VM dependency.

## Run locally

From the repository root, with Bun, Cargo, Lean 4.35.0 (including Lake) and
cargo-kani 0.67.0 already set up on PATH:

	bun scripts/verify-dict.ts

The [runner](../../scripts/verify-dict.ts) builds the local Lake package, audits
the exported results and checks all six Rust harnesses by name. No Mathlib is needed.
For individual diagnostics run `lake build` and `lake env lean Audit.lean` in
this directory, or `cargo kani -p hiko-dict` at the repository root. Do not
turn off unwinding assertions. A timeout or unreachable test scenario is not
evidence for that scenario. Run `cargo test --locked -p hiko-dict` for the
separate larger BTreeMap differential fixtures.

## What the model proves

[Dict.lean](Dict.lean) uses natural-number ranks for logical keys. Any finite
set of string keys can be ranked in exact byte order. This assumes a stable
total order; it does not verify string comparison. Values have arbitrary type.
Empty height is zero. Good checks both metadata fields and the strict AVL
condition recursively. Valid adds strict pairwise order of the in-order list.
These are input requirements, not assumptions about the output of updates.

| Rust | Lean result and interpretation |
| --- | --- |
| make, balance | balanced: with good children at most two levels apart, restore strict balance, recompute metadata and preserve the exact entry sequence. A tie uses a single rotation. |
| insert | grows, insert_spec, put_mem, put_order: height grows by at most one; match independent ordered-list replacement. |
| take_min, remove | pop_ok, shrinks, remove_spec: split off exactly the first entry, lose at most one level, and match filtering out the requested key. |
| get | lookup, updates: presence is list membership. A replacement changes only its key; deletion removes only that key. |
| visit, cached size | traversal, distinct_size, update_valid: reverse agrees with forward traversal reversed, keys are distinct, count is exact and updates preserve validity. |
| search and metadata bounds | get and comparisons project from one search. lookup_cost bounds its three-way comparisons. recurrence and min_nodes imply height_bound. intermediate_height checks the two successive construction levels given child heights at most 46. |

A tree of height 46 needs at least 4,807,526,975 entries. Thus a valid tree
whose size fits u32 has height at most 45. This is not a bound on compared
bytes, machine stack frames, wall time or VM work. The model uses unbounded
arithmetic: it does not promise that inserting a new key at u32::MAX succeeds.

The model is immutable by construction. It may rebuild a path for a missing
key where Rust returns the old handle. On a hit with an empty left child, it
returns the right tree without calling pop. The model describes contents, not allocation
order, sharing or fallible effects. The impossible rotation branches return
nil in the model; balanced rules out losing entries on the stated domain.
[Audit.lean](Audit.lean) reports dependencies of 18 theorems. Only Lean's
propext, Classical.choice and Quot.sound are allowed by the runner.

## Rust bounds and assumptions

The [Kani harnesses](../../crates/hiko-dict/src/verification.rs) use a 16-slot
append-only arena. Handles and values are u8; comparison ignores the low key
bit so distinct handles can compare equal. Expected pairs are given directly,
not obtained from AVL lookup. A separate walk checks cached fields and balance.

| Harness | Inputs and witnesses | Unwind |
| --- | --- | --- |
| four_rotations | Four fixed three-key insertion orders, all u8 value triples; check the median, forward entries and lookups on old versions. | 5 |
| replacement_and_miss | Key handle 2 and every pair of u8 values on a singleton; replace via an alias, delete a distinct absent key without allocating, delete to empty and reread the original. | 2 |
| successor | Seven fixed keys with arbitrary u8 values; remove the root with a non-leaf successor and recheck both versions. | 6 |
| deletion_tie | Five keys, one arbitrary repeated value; delete opposite an equal-height pair and check the new root and entries. | 7 |
| failed_double_rotation | One right-left insertion with arbitrary value. Check success and inject failure at each of its 17 read, comparison and allocation calls, including the last allocation. Check every pre-existing node field. | 19 |
| checked_metadata | Synthetic child caches: every u32 size pair and every left u8 height with right height zero. Check make against wider arithmetic and require overflow before allocation. | No loops or recursion |

The fixed operations run unconditionally; the failure sweep also asserts the
successful path length and the exact call reached for each injected error.
Kani may report unreachable checks in library code. This is not a proof over
arbitrary histories or all stores. Real stores must preserve handles during
operations, keep published nodes immutable, compare consistently and allocate
fresh nodes. Failure need not refund charges or discard intermediate nodes.
GC, Fiber transport, quotas and physical memory are outside these proofs.

### Negative control

In a disposable copy of the crate only, change the left-heavy single rotation
from `make(s, a.left, a.entry(), Some(y))` to `make(s, None, a.entry(), Some(y))`.
Run `cargo kani --harness four_rotations` there. Require the entry-count
assertion to fail, not merely a tool or compilation error. Discard the copy
and run the full runner on the unchanged checkout. When changing the Rust
algorithm, review its correspondence with the model again.
