# Hiko’s influences: what does a program mean?

If a function accepts a user ID, can I pass an order ID with the same digits?
Can I manufacture a user ID from `0`? If I have a valid ID, may I read that
user’s files? These are three different questions: **identity, validity and
authority**. A language can answer one without answering the others.

This is a research map, not a feature list. [Hiko’s design outline](../project/whitepaper.md)
identifies Standard ML as its starting point. The linked Hiko studies document
other comparisons. The remaining languages are lenses for evaluating a design,
not claims of historical ancestry or proposals to adopt their syntax.

## Start with the guarantee

| Question a caller can ask | Mechanisms to compare | What would distinguish them? |
|---|---|---|
| Can I substitute one value for another? | ML datatype, Haskell `newtype`, Rust struct, Ada derived type | Swap two IDs whose payload is `42`. Does the program still type-check? |
| Can I construct one myself? | SML opaque signature, OCaml abstract type, Rust private field | Try the hidden constructor, then try the public factory with `0`. Different checks should fail. |
| What can I do with any such value? | Haskell class, Rust trait, ML module signature | Add a second type with the same operation. Can old code use it without making the types equal? |
| Which inputs are admissible? | Ada subtype, Hiko range, Typed Racket refinement, SPARK contract | Try a negative literal, an unknown integer and a value already checked. Where is each obligation discharged? |
| What does failure mean? | `Option`, `Result`, `Either`, process termination | Distinguish an empty search, a failed request and a denied operation. Does the callback run? |
| What might this computation do? | Haskell `IO`, Koka effect row, Blood service requirement | Pass a logging function instead of a pure function. What changes in the caller’s interface? |
| Who supplies and permits the operation? | Roc platform, Lua host, Hiko host policy | Keep the program fixed. Replace a writer with a recorder, then deny the write. |
| Who owns unfinished work? | Erlang links and monitors, Elixir supervision, scoped tasks | End the parent while a child is blocked. Who observes failure, cancels work or restarts it? |

## Opaque types versus Rust traits

They solve different problems. **Opacity controls what clients know about a
type. A trait describes operations available on a type.** A design can use both.

Hiko’s [UserId module](../../src/Domain/UserId.hml) exposes this interface
(excerpt; `Result` is imported):

```sml
signature USER_ID = sig
  type UserId
  val create : Int -> Result(UserId, UserIdError.Error)
  val value : UserId -> Int
end
```

The implementation uses `structure UserId :> USER_ID`. Clients can read the
integer with `value` but cannot call the hidden `CheckedUserId` constructor.
This is not secrecy. It is control over **construction**. The positive-number
rule comes from `create`, not from `:>`; a faulty implementation could still
accept zero. A valid number does not establish that a user exists.

| Design move | Hiko | Rust | What it does **not** establish |
|---|---|---|---|
| Give a representation a convenient name | `type UserId = Int` | `type UserId = i64;` | A new identity. An alias still accepts the underlying type. |
| Introduce a distinct identity | `datatype UserId = UserId of Int` | `pub struct UserId(pub i64);` | Validity. A public constructor still admits zero. |
| Restrict construction | Abstract signature member, opaque ascription and checked `create` | `pub struct UserId(i64);` with a private field and checked public constructor | That every implementation path enforces the intended rule. Audit all ways in, including decoders. |
| Share a behavior | Pass a projection function such as `UserId.value` explicitly | Implement a `HasId` trait and require `T: HasId` | That two implementors are interchangeable wherever a specific `UserId` is required. |

For example, a renderer can accept both user and order IDs through a shared
projection. A function deleting a user should still require **UserId**, not
“anything with an ID.” Generalizing that argument would erase the distinction
we introduced to prevent the mistake.

Rust’s [return-position `impl Trait`](https://doc.rust-lang.org/reference/types/impl-trait.html)
also hides a concrete type behind promised operations. It is not the same as a
private-field newtype: the caller need not be able to name the hidden type.
Likewise an ML signature can group related types and values; it is not an
implicit search for trait implementations. See [Hiko modules](../language/modules.md)
for the supported subset.

**Check the distinction:** the [runnable example](../../examples/language-design/domain/validated_identifiers.hml)
constructs both IDs from `42` and rejects `0` and `~1`. The
[compiler tests](../../crates/hiko-compile/tests/module_isolation.rs) separately
reject swapped IDs, raw integers and hidden constructors. A positive round trip
alone would miss all three mistakes.

## Languages and the decisions they illuminate

### Standard ML — identity and abstraction

A datatype declaration introduces an identity; a type synonym does not. In
`datatype UserId = UserId of Int`, the first `UserId` names a type and the
second names a value constructor. They need not have the same spelling.
Opaque ascription can keep the constructor out of the client’s vocabulary.
Hiko also takes strict evaluation, inference and pattern matching from this
tradition. See [Hiko versus SML](../language/sml-deltas.md) for the differences,
including the smaller module language.

### OCaml — what may a client observe?

An OCaml signature can expose `type t`, reveal an equation such as `type t = int`,
or expose a [private variant](https://ocaml.org/manual/5.3/privatetypes.html)
whose cases clients can inspect but not construct directly. This gives a useful
intermediate choice: must callers know the cases, or do they only need a
projection? Hiko’s ID example publishes a projection, not the cases. OCaml 5
also illustrates that supporting effect handlers and tracking effects in every
function type are separate decisions.

### Haskell — identity, behavior and evaluation

A [`newtype`](https://www.haskell.org/onlinereport/haskell2010/haskellch4.html)
can distinguish two interpretations of an integer. A class constraint such as
`Show a` says how generic code may use `a`, not which domain it belongs to.
`IO a` describes an action yielding `a`; it does not identify which files the
host permits. Evaluation matters too: in non-strict Haskell an unused default
need not be evaluated. In strict Hiko, pass a fallback function to
`Option.or_else` if the fallback must run only on absence.

### Rust — contracts at the boundary

[Traits](https://doc.rust-lang.org/reference/items/traits.html) let generic
functions require behavior. Visibility and nominal structs protect construction.
`Result<T, E>` makes a recoverable failure part of the return type. Ownership
answers yet another question: who may use a resource after transfer? Compare
Hiko’s [host-issued handles](../architecture/host-handles.md): a script holding
a value of the right type still depends on host checks. Hiko does not acquire
Rust’s borrow checker by having a Rust implementation.

### Ada — a subset is not a new domain

Ada’s `subtype` can constrain a type’s values; a derived type introduces a new
type. Two counts in the same interval are not necessarily the same unit. Use a
range to express “fits in 0 through 255” and a distinct identity to express
“red channel” versus “retry count.” Ada can check a constraint on assignment;
Hiko’s [integer-range study](integer-ranges.md) explains the different choice:
check an unknown integer before using it as a narrower value. Arithmetic does
not in general preserve the narrower range.

### SPARK — what would constitute a proof?

SPARK, the verification-oriented Ada subset, makes it possible to state
preconditions and postconditions and discharge [proof obligations](https://docs.adacore.com/spark2014-docs/html/ug/en/source/proof_checks_table.html).
“Input is in range” and “increment cannot overflow” are different obligations:
the largest admissible input is the counterexample to try. A passing Hiko
boundary test is evidence for that case, not a proof over all inputs. See the
[verification coverage matrix](../verification/verification.md) for the scope
of the existing models and implementation checks.

### Erlang and Elixir — failure belongs to a process

Erlang distinguishes ordinary return values from process exits. A monitor lets
another process observe an exit; a link can propagate exit signals. Neither
alone specifies a restart policy. Elixir’s [OTP supervisors](https://hexdocs.pm/elixir/Supervisor.html)
make restart policy explicit. Contrast Hiko’s [isolated processes](../architecture/runtime.md):
ask what can cross a spawn boundary, what a join observes and what happens to
children when the parent exits. A child failure observed by its parent is not
permission for the current process to catch its own exhausted budget.

### Roc — application versus platform

[Roc platforms](https://www.roc-lang.org/platforms) separate the application’s
requirements from the host implementation. Try keeping a report application
unchanged while a local writer and a recording writer implement the same
interface. Then remove permission to write. A recorder that succeeds without
writing is **not** a denial test. Hiko has [native host interfaces](../architecture/extensions.md);
the three-host comparison is an experiment, not a claim that Hiko implements
Roc’s platform contract. See also the [Roc comparison proposal](https://github.com/vectorian-rs/hiko/pull/438).

### Blood — dependencies through callbacks

The [Blood project](https://github.com/anomalyco/blood/tree/fed349c15088e45aa5290af9e7d3917e7eeeb3f9)
describes functions declaring services such as a clock or filesystem, with
replaceable implementations for tests. This is an evolving pre-alpha design.
The [HN discussion](https://news.ycombinator.com/item?id=51013015) raises a
[useful higher-order question](https://news.ycombinator.com/item?id=51015566):
what must a traversal declare if a caller supplies a callback that writes a file?
That is a question to test, not a reported defect in Blood.

Compare three executions: an empty input, a nonempty input with a pure callback,
and a nonempty input with a writer. A static requirement describes what **may**
happen. A trace says what **did** happen. A policy determines what the host
**permits**. In particular, an empty trace cannot establish purity. Hiko currently
uses [explicit function arguments](../language/effects.md); [inferred purity](https://github.com/vectorian-rs/hiko/pull/437)
is research, not a checked property of ordinary Hiko arrows.

## Other comparisons worth keeping

| Reference | What it adds to the comparison |
|---|---|
| F# | `Option.bind` and `Result.map` illustrate composing outcomes without conflating them. In Hiko, mapping a search over a successful empty listing gives `Ok None`; a failed listing skips the search. See [error handling](../language/error-handling.md). |
| Typed Racket | Occurrence typing asks what a predicate establishes **inside a branch**. Compare [Hiko’s narrower range rules](integer-ranges.md), not a general refinement system. |
| Koka | Effect rows can relate a traversal’s effects to its callback’s effects. Compare [Hiko’s effect-typing study](effect-typing.md) with the [current migration guide](../language/effects.md); older handler designs are not current behavior. |
| Lua | Embedding separates the interpreter from functions installed by the host. Compare making a name available with permitting an operation on a particular path. The [interpreter study](2026-11-interpreter-research.md) separately examines VM design. |
| CakeML | A semantics and a verified compiler make preservation of meaning an explicit research goal. The [Hiko typing experiment proposal](../verification/cakeml-strategy.md) is not a verified Hiko compiler. |

The [historical effects survey](effects-design.md) also compares Eff, Frank,
Links, Unison and Scala’s ZIO. It asks how to express and handle operations;
it predates the removal of local handlers from Hiko. For the distinct question
of representation, compare [four octets as an address or a color](../measurements/ipv4-representations.md):
even identical bounds do not give two values the same meaning.

## Studies and how to use them

| Source | Question to bring back to Hiko |
|---|---|
| Damas and Milner, [*Principal type-schemes for functional programs*](https://doi.org/10.1145/582153.582176) (1982) | Which type can be inferred without an annotation? Distinguish the calculus in the paper from Hiko’s [value restriction and language rules](../language/definition.md). |
| Mitchell and Plotkin, [*Abstract types have existential type*](https://doi.org/10.1145/44501.45065) (1988) | Can a client rely only on the supplied operations while the implementation changes representation? Try replacing the hidden integer with a record. |
| Leijen, [*Koka: Programming with Row Polymorphic Effect Types*](https://arxiv.org/abs/1406.2061) (2014) | Can one callback signature preserve the difference between a pure traversal and a logging traversal? |
| Reinking et al., [*Perceus: Garbage Free Reference Counting with Reuse*](https://doi.org/10.1145/3453483.3454032) (2021) | When is reuse unobservable to clients? The [Hiko reuse study](2026-11-perceus-reuse.md) examines the assumptions rather than promising a speedup. |
| [Hiko’s TLA+, Quint, Lean and Loom evidence](../verification/verification.md) | Was the claim checked on a model, proved for a formalization or exercised on the runtime? Record the missing connection as well as the result. |

For a new influence, start with **two programs that ought to behave differently**.
Name the observation that separates them, who enforces it and when. If swapping
two IDs, skipping a callback or denying a write changes nothing observable, the
comparison has not yet identified the guarantee Hiko needs.
