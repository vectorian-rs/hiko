# Hiko’s influences: what does a program mean?

If a function accepts a user ID, can I pass an order ID with the same digits?
Can I manufacture a user ID from `0`? If I have a valid ID, may I read that
user’s files? These are three different questions: **identity, validity and
authority**. A language can answer one without answering the others.

This is a research map, not a feature list. [Hiko’s design outline](../project/whitepaper.md)
identifies Standard ML as its starting point. The linked Hiko studies document
other comparisons. The remaining languages are lenses for evaluating a design,
not claims of historical ancestry or proposals to adopt their syntax.

For language documentation, start with a task. Follow a [directory lookup](#what-should-a-type-say-about-a-lookup)
from [construction](#opaque-types-versus-rust-traits) through [pipes and recovery](#pipes-and-railway-oriented-programming).
Then ask [what must load](#what-must-happen-before-a-library-can-return-an-error),
[what authority is needed](#what-can-a-reference-authorize) and
[what evidence would justify the guarantee](#what-would-prove-the-constructor-correct).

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

## What should a type say about a lookup?

A directory accepts an integer from a form. It can reject the number, fail to
reach the service, find nobody or return a name. Returning a string with an
empty default would make three of those outcomes indistinguishable. Which
ones should a caller be able to handle differently?

| Contract | What a caller learns | What is missing? |
|---|---|---|
| `Int -> String` | A normal return is a string. | No separate outcome for absence or failure. |
| `UserId -> Option(String)` | Only checked IDs enter; a miss is ordinary. | No recoverable service failure. |
| `UserId -> Result(Option(String), Error)` | A successful search may find nothing. | The caller must first obtain a checked ID. |
| `Int -> Result(Option(String), Error)` | The boundary can accept untrusted input. | The error cases must say whether validation or lookup failed. |

These are alternative interface sketches, not four overloads. Use the last
contract at the form boundary and the third inside the directory. A caller
with a checked ID should not have to convert it back to an integer just to
call the next library.

[Gleam’s opaque types](https://tour.gleam.run/advanced-features/opaque-types/)
let a module control which values clients can construct. [Elm’s Result](https://guide.elm-lang.org/error_handling/result)
lets the caller distinguish the reasons an operation failed. Together they
suggest a useful documentation rule: **say what the input already guarantees,
then name the decisions the output leaves to the caller.**

### Which states should be impossible?

A screen has a different job from the lookup. Three independent fields such as
`loading`, `name` and `error` permit a screen that is loading, showing a name
and reporting a failure at once. If the screen must show exactly one of these
states, follow [Elm’s custom type approach](https://guide.elm-lang.org/types/custom_types)
and give each state exactly the data it needs. In Hiko, a view could use:

```sml
datatype View = Idle | Searching | Missing | Found of String | Failed of String
```

Only `Found` has a name. Only `Failed` has a message. The view can render a
structured error as text because its job is display. The library should keep
the cause typed so another caller can decide whether to retry. If a later
requirement says to show the old name during a refresh, add a state that
carries it. What counts as an impossible state depends on the task.

## Pipes and railway-oriented programming

Here is a Hiko example using the repository’s [checked ID](../../src/Domain/UserId.hml).
The directory is a deterministic stand-in: ID 1 exists, ID 2 simulates an
outage and every other valid ID misses. No network request is involved.

```sml
import Proj.Domain.UserId (type UserId)
import Std.Option (Some, None)
import Std.Result (Ok, Err)

structure Directory = struct
  datatype Error = InvalidId of UserIdError.Error | Unavailable

  fun lookup (id : UserId) =
    case UserId.value id of
        1 => Ok (Some "Ada")
      | 2 => Err Unavailable
      | _ => Ok None

  fun find n =
    UserId.create n
    |> Result.map_err InvalidId
    |> Result.bind lookup
end
```

| Input | Does `lookup` run? | Result of `Directory.find` | Possible caller action |
|---|---|---|---|
| `0` | No | `Err (Directory.InvalidId UserIdError.NonPositive)` | Ask for a positive number. |
| `1` | Yes | `Ok (Some "Ada")` | Display the name. |
| `2` | Yes | `Err Directory.Unavailable` | Report an outage. |
| `3` | Yes | `Ok None` | Offer to create a record. |

Read the two paths from left to right:

```text
Ok id     → map_err keeps the ID  → bind calls lookup → found, missing or unavailable
Err cause → map_err wraps cause   → bind skips lookup → invalid ID
```

The pipe does **ordinary application**. Hiko [rewrites](../../crates/hiko-syntax/src/desugar.rs)
`x |> f a` as `(f a) x`. It passes the entire value, even an `Err`. The
[Result functions](../../libraries/Std-v0.1.0/modules/Result.hml) decide which
callback runs. This is the distinction behind Scott Wlaschin’s F# explanation
of [railway-oriented programming](https://fsharpforfunandprofit.com/rop/).

| Step | On `Ok x` | On `Err e` |
|---|---|---|
| `Result.map f` | Return `Ok (f x)`. | Keep the error. |
| `Result.bind f` | Return the result of `f x` directly. | Skip `f` and keep the error. |
| `Result.map_err f` | Keep the success. | Return `Err (f e)`. |
| `Result.or_else f` | Keep the success. | Run `f e` to attempt recovery. |

In the example, `map_err` wraps the original cause so both stages share
`Directory.Error`. Replace `bind lookup` with `map lookup` and the outage
becomes `Ok (Err Directory.Unavailable)`. A caller examining only the outer
tag would mistake a failed lookup for success. Conversely, `Ok None` is a
success: `Result.or_else` will not recover a missing name.

[Gleam pipelines](https://tour.gleam.run/functions/pipelines/) normally insert
the value as the first argument. Compare Gleam’s [result.try](https://hexdocs.pm/gleam_stdlib/gleam/result.html#try)
with Hiko’s callback-first `Result.bind`. Similar-looking pipes need not put
the data in the same argument position.

**When should work stop?** A lookup depends on a valid ID, so pass the lookup
as a callback. Hiko is strict: constructing a fallback value in advance does
not defer its effects. For independent form fields, use `Result.validate_both`
to retain both failures in argument order. Neither strategy rolls back a write
that already happened. See [error handling](../language/error-handling.md) for
wrapping causes and choosing where to render them.

## What must happen before a library can return an error?

Suppose the cache lacks `Std.Result` and no override or bundle supplies that
locked module. Even `Directory.find 0` cannot run. There is no
`Result` for the script to inspect. This failure belongs to the tool loading
the program, not to the directory service.

| Boundary | What can go wrong? | Who can respond? |
|---|---|---|
| Resolve and verify source | A locked module is missing or its bytes disagree with the lock. | The tool reports the failure. Repair the cache explicitly with `hiko install`; compilation does not fetch replacements. |
| Check the interface | A caller imports a hidden constructor or passes an order ID. | The author changes the program. Selecting a type does not expose its representation. |
| Admit an operation | A loaded library requests host access that policy denies. | The host enforces the refusal. Importing the library grants no permission. |
| Execute an admitted operation | A service reports a recoverable failure. | The library returns a structured error. The caller can branch on its cause. |

[Starlark’s load statement](https://github.com/bazelbuild/starlark/blob/master/spec.md#load-statements)
separates selecting exported bindings from how the host locates a module.
Hiko’s [import rules](../language/imports.md) also specify where to look. For a
locked module the live compiler checks an explicit local override, then a
matching host bundle, then the cache if no bundle matches. Failed verification
is not permission to try a different source. A valid pin identifies expected
bytes; it does not certify their behavior. A sealed artifact can carry those
bytes with it. Sealing changes the source of the code, not its authority.

Identity survives loading. Importing the same declaration through two paths
must not create two incompatible IDs. Two packages declaring their own private
`Box.T` must not become interchangeable just because the names match. Compare
the [module isolation tests](../../crates/hiko-compile/tests/module_isolation.rs)
with the [offline compilation tests](../../crates/hiko-cli/tests/offline_compilation.rs):
one checks what names mean, the other checks which bytes can enter the program.

## What can a reference authorize?

[Pony reference capabilities](https://tutorial.ponylang.io/reference-capabilities/)
express how references may be aliased and used. For example, a `val` reference
allows shared reading of immutable data. E’s object-capability model asks a
different question: which objects can this code reach? In [E’s file loader](https://github.com/kpreid/e-on-java/blob/master/src/jsrc/org/erights/e/meta/java/io/FileGetter.java),
a resolver gives a file name operational meaning. Passing a client a reader
for one file instead of a general resolver changes what it can request.

For Hiko, document these questions separately. Can the value cross a
[process boundary](../architecture/runtime.md)? Can the receiving code use
it to access a resource? A path string can describe a file without granting
access. A callback can exercise authority it already has. A terminal host
refusal in the current process cannot be caught with `Result.or_else`.

## What would prove the constructor correct?

A hidden constructor restricts clients. What if its author writes `n >= 0`
instead of `n > 0`? The abstract signature still fits. The test for zero fails.

- [F* refinement types](https://fstar-lang.org/tutorial/book/part1/part1_getting_off_the_ground.html#boolean-refinement-types)
  can attach the predicate to the integer itself. Returning zero then requires
  establishing the false proposition that zero is positive.
- [Dafny postconditions](https://dafny.org/dafny/OnlineTutorial/guide) can relate
  input and output: if construction succeeds, the stored number is positive
  **and equals the input**. The second clause rules out returning 1 for every ID.

For a Hiko library, write both obligations down. Test rejection of zero and
round trips for distinct valid inputs. Treat these as regression witnesses,
not universal proofs. Neither obligation says that a directory entry exists.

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

## How to turn a comparison into language documentation

Start with **two programs that ought to behave differently**. In the directory
example, change only `bind` to `map`. The input and service stay the same, but
the caller must now inspect two results. That difference belongs in a language
guide even if both programs type-check.

For each feature, give the reader a way to answer these questions:

1. **Intent:** Which mistake should the caller be unable to make?
2. **Static rule:** Which names, types and constructors are visible? Show one rejected expression.
3. **Evaluation:** Which function runs next? Show an input that skips it.
4. **Outcome:** Which cases can the caller distinguish, recover from or deliberately combine?
5. **Environment:** Which libraries and host grants are required? What fails before the first expression runs?
6. **Evidence:** Which example, negative test or proof supports the claim? What remains unchecked?

Use the [whitepaper](../project/whitepaper.md) for intent and the
[language pages](../language/index.md) for current rules. Label proposals as
research. Review the finished page with the [documentation rubric](../project/how-to-document-hiko.md).
