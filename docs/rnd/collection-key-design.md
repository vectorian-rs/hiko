# Native Int keys for Dict and Set

**Proposal, not implemented.** [#406](https://github.com/vectorian-rs/hiko/issues/406)
tracks the decisions. The baseline is `b099436`. The recommendation is to let
one collection contain either String keys or signed Int keys, never a mixture.
Keep ordering deterministic and reject unsupported keys at compile time, even
when a helper hides the collection. Performance and layout effects are **unmeasured**.

## What changes for a caller?

Today [Dict](../../libraries/Std-v0.1.0/modules/Dict.hml) takes a value type
and fixes the key to String. [Set](../../libraries/Std-v0.1.0/modules/Set.hml)
is opaque and stores a dictionary of Unit values. This example works today and
should run unchanged after migration:

```sml
import Std.Dict
import Std.Set
import Std.Stdio
val d = Dict.from_list [("2",1),("10",2),("2",3)]
val s = Set.from_list ["2","10","2"]
val _ = case (Dict.to_list d, Set.to_list s) of
  ([("10",2),("2",3)],["10","2"]) => Stdio.println "ok"
  | _ => Stdio.println "wrong"
```

Expect `ok`: exact UTF-8 bytes put `"10"` before `"2"`. The last value for
`"2"` wins, and the set includes it once. With **proposed** Int keys, the same
operations on `2` and `10` must visit `2` first. Compare signed values directly,
not by subtraction (which can overflow) or decimal conversion (which changes order).

| Current annotation | Proposed annotation | Meaning |
|---|---|---|
| `Dict.Dict(Int)` | `Dict.Dict(String, Int)` | String keys, Int values |
| `Set.Set` | `Set.Set(String)` | String elements |
| Not available | `Dict.Dict(Int, String)` | Int keys, String values |
| Not available | `Set.Set(Int)` | Int elements |

**Q1: recommend one breaking arity change.** Keep operation names and argument
order. Explicit type imports shorten `Dict.Dict(k, v)` to `Dict(k, v)`.
Do not overload one name at two arities or introduce parallel `IntDict` and
`StringDict` APIs. Generic helpers should work for both domains. Preserve Set
opacity: a `Dict.Dict(k, Unit)` is not a public constructor for `Set.Set(k)`.

## The key restriction must survive the collection

```sml
import Std.Dict
fun count k = Dict.size (Dict.insert k () (Dict.empty ()))
```

Today `count` takes a String. Under the proposal, `count "x"` and `count 42`
should both work in one program, but `count true` must fail. A checker that
inspects only the resulting function type sees a parameter and a Natural
result, **no dictionary**. Giving this function an unrestricted `k -> Natural`
signature would promise more than it implements.

**Q2: recommend a closed constraint on type variables.** Only String and full
signed Int qualify, including transparent synonyms. This is an internal rule,
not new source syntax, a user comparator or a general typeclass system. Do not
look through an opaque identifier to admit its private representation. Reject
Word, Bool, Float, composite keys and proper Int subranges as key types. For a
Natural key, use `Natural.to_int` before insertion. Preserve the existing
[scalar widening rules](../language/numerics.md#integer-subranges); never widen
an entire list or dictionary by treating its parameter as covariant.

Implementation obligations:

- When [unification](../../crates/hiko-types/src/infer/unify.rs) links variables,
  transfer the restriction to whichever representative survives. Check concrete
  bindings regardless of operand order. Charge inference work for new traversals.
- Preserve the restriction through [generalization and freshening](../../crates/hiko-types/src/infer/generalize.rs),
  including direct instantiation in [expressions](../../crates/hiko-types/src/infer/expr.rs).
  Test partially applied operations and helpers like `count`, not only literals.
- Carry restricted parameter positions through aliases, abstract types and
  [imported interfaces](../../crates/hiko-types/src/infer/interface.rs). Test
  cold and cached imports, renaming and re-exports. Never key the rule on a
  module being spelled `Set`.
- During [signature matching](../../crates/hiko-types/src/infer.rs), distinguish
  a rigid variable restricted by `Set(k)` from an unrestricted one. Reject a
  signature promising `count : k -> Natural` for all `k`. Check invalid type
  applications even when no value is constructed.

### Empty collections

Keep the value restriction. Do not choose String just because a key is unknown.

| Case | Proposed result |
|---|---|
| `Dict.size (Dict.empty ())` | Accept; no key escapes. |
| `val d = Dict.empty ()` used first with Int, then String keys | Reject the second use. One binding shares one weak key variable. |
| `fun fresh () = Dict.empty ()` called separately at both key types | Accept; each call instantiates the factory independently. |
| Unresolved weak key exported by a module | Require a concrete annotation or a generalizable factory; do not silently quantify it. |

The [baseline probes](https://github.com/vectorian-rs/hiko/issues/406#issuecomment-7888597391)
checked shared versus fresh **value** types and a parameterized opaque module.
They do not demonstrate the proposed key inference or export rules.

## One persistent tree, two key representations

The [AVL implementation](../../crates/hiko-dict/src/lib.rs) uses the same type
for keys and child handles. That works because the [VM store](../../crates/hiko-vm/src/builtins/dict.rs)
currently uses a heap reference for each. Separate `Store::Key` from `Handle`
through node construction, comparison, updates and traversal. Prefer a private
VM key with two cases, `String(GcRef)` and `Int(i64)`. Child links remain heap
references. This keeps one balancing algorithm and avoids requiring an Int box.
Do not define an ordering between the two cases. Validate key tags even on an
empty tree and reject mixed domains on a populated tree at the native boundary.

| Boundary | What to preserve or verify |
|---|---|
| Native signatures | Change the [internal arity](../../crates/hiko-builtin-meta/src/internal.rs) and [builtin schemes](../../crates/hiko-builtin-meta/src/signatures.rs) together. The private empty call can witness both variables with `('k * 'v) list -> ('k, 'v) BuiltinDict.t`; still accept only `[]`. Never exempt it from result-variable validation. |
| Two parsers | [Native type parsing](../../crates/hiko-builtin-meta/src/native_type.rs) filters runtime postfix constructors to arity one. [VM shape parsing](../../crates/hiko-vm/src/shape_check.rs) treats multi-argument applications as datatype layouts. Test binary Dict in both, malformed arities and feature-off builds. Do not broaden extension access. |
| Heap and GC | [HeapObject](../../crates/hiko-vm/src/value.rs) contributes to admission estimates for unrelated objects too. Check actual node, root and enum sizes against baseline, not just the existing size ceiling. Trace String keys, heap values and child links, never Int bits. Preserve scan prepayment. |
| Host work | Keep String charges for visits, allocations and comparison (`1 + min(byte lengths)`). Proposed Int comparison charge: one unit, separate from visits and allocations. Validate exhaustion paths; fewer charged units do not prove a speedup. |
| Fiber transfer | [Message sizing, materialization and rebuild](../../crates/hiko-vm/src/sendable.rs) currently assume heap keys. Preserve key/value order, scalar byte costs, depth and receiving heap limits. Round-trip nested snapshots under forced GC and test rejection at quota boundaries. |

## Evidence required before adoption

1. **Compatibility.** Migrate both Std modules, package and lock hashes, explicit
   annotations, generated domain inventories, examples and migration notes.
   Check [public type names](../../crates/hiko-cli/tests/public_type_names.rs)
   and [module isolation](../../crates/hiko-vm/tests/module_isolation.rs). Replace
   the current negative Int insertion case with positive Int and negative mixed
   and unsupported keys. Retain the unrelated negative tests.
2. **Correctness.** Use an [independent oracle](https://github.com/vectorian-rs/hiko/issues/405)
   for complete ordered results and old snapshots. Include signed extrema,
   negatives, `2` versus `10`, UTF-8 prefixes, duplicate replacement, stored
   `None` versus absence, absent removal and Set deduplication. Recheck forward
   and reverse traversal, height, size, rotations and deletion. The [Lean model
   and bounded Kani checks](../../verification/hiko-dict/README.md) do not prove
   Rust refinement, GC safety, transfer correctness or quota enforcement.
3. **Measurement.** Freeze [benchmark infrastructure](https://github.com/vectorian-rs/hiko/issues/397),
   inferred String clients, inputs and expectations before changing collections.
   Allow only reviewed treatment and pin differences. Compare String to String;
   report Int separately as a new series. Include raw timings, VM and host work,
   successful GC object counts and separate retained-byte estimates. Keep the
   [exact-commit VM gate](../measurements/performance.md#exact-commit-vm-gate)
   independent of [collection qualification](https://github.com/vectorian-rs/hiko/issues/407).

The [current accounting contract](../builtins/accounting-matrix.md#stddict)
remains authoritative. No new key type, representation, charge or performance
threshold is approved by this note.
