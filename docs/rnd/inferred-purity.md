# Can Hiko guarantee purity with one function arrow?

**Research proposal, not implemented or proved.** Pure functions compute values.
Effectful functions may interact with the outside world. The compiler would
check the separation; the runtime would still decide what is allowed.

Today [function types](../../crates/hiko-types/src/ty.rs) carry an argument and a
result, not an effect. The [file listing example](../../examples/filesystem/glob_walk.hml)
uses `List.map Stdio.println rs_files`. This proposal would reject that use of
`List.map`. It does not restore [local effect handlers](../language/effects.md).

## What the programmer sees

Use `snake_case`, keep `->` and mark named effectful operations with `!`.
Like [Roc](https://www.roc-lang.org/docs/stable/langref/functions/), infer the
effect from the body. Unlike Roc, try keeping one arrow in source. The suffix
is a checked claim, not the source of truth or a permission grant.

Proposed syntax, using existing [string templates](../language/definition.md#string-templates):

```sml
import Std.Eff
import Std.List
import Std.Stdio

fun greeting name = $"Hello, {name}!"

fun greet! name = Stdio.println! (greeting name)

fun greet_all! names =
  names
  |> List.map greeting
  |> Eff.try_do! Stdio.println!
```

Keep `List` pure. In `Std.Eff`, visit elements left to right, sequentially:

| Proposed operation | Callback returns | Outcome |
|---|---|---|
| `Eff.do!` | `Unit` | `()`; reject a callback returning a `Result` |
| `Eff.try_do!` | `Result(Unit, e)` | First `Err`, otherwise `Ok ()` |
| `Eff.traverse!` | `Result(b, e)` | First `Err`, otherwise `Ok` with the results in order |

Both fallible operations stop at the first error. This matters for migration:
`Stdio.println` [returns a `Result`](../builtins/builtins.md). Replacing a map
that attempts every print with `try_do!` changes which lines get printed after
a failed write. A policy refusal must still terminate execution, not become `Err`.

## What the compiler must preserve

```sml
fun make_printer prefix =
  fn text => Stdio.println! ($"{prefix}: {text}")

val log! = make_printer "build"
```

Creating `log!` is pure. Calling it is not. A single flag on `make_printer`
cannot express both facts. Internally, each function arrow needs the effect
of **that application**, called its latent effect. Evaluating a call combines
the effects of evaluating the callee, evaluating the argument and invoking
the function. Any one of the three can make the call effectful.

- Accept `List.map make_printer prefixes`: it builds closures without printing.
- Reject `List.map log! lines`, including after passing `log!` through an
  identity function, a record or an imported module.
- Reject an unmarked function that calls `log!` even in one branch of a
  recursive definition, or discards the result with `val _ = ...`.

**Open design question:** how does a separately written signature distinguish
`String -> (String -> Unit)` with a pure returned function from the same shape
with an effectful one? The outer name cannot say. Preserve inferred effects
across imports and check ascription against them. Reject ambiguous boundaries
rather than assuming purity. Test returned closures, curried calls and callback
parameters before deciding whether nested types need an annotation.

## What would count as a guarantee?

**Proof target:** for a well-typed expression classified as pure, in an
environment satisfying its types and effect bounds, every finite execution
prefix has an empty trace of external operations attributable to that expression.
Count attempts, including denied requests, not just successful writes. Include
host observations such as time and entropy, and initiating concurrent work.
Exclude internal allocation, scheduling bookkeeping and budget accounting.
Purity promises neither termination nor success.

Start with the [sequential core proof experiment](../verification/cakeml-strategy.md).
Show that each step of a pure expression emits no external event and preserves
its pure bound. Induct over prefixes, so printing before looping is not a loophole.
State which constructs the model covers. A proof for that model would not prove
the Rust compiler, bytecode, VM or arbitrary native code correct.

Native classifications are trusted inputs. Reject missing classifications or
treat them as effectful. A provider claiming purity while reading the clock
violates the premise. Separately test that a pure wrapper around a host read
fails checking even with a grant, and that an effectful wrapper without a grant
cannot dispatch the read. Use a recording host, not a live service.

## Candidate PRs, in order

1. **This research note.** Review the guarantee, non-goals and counterexamples.
2. **Core model.** Specify the event trace and prove the prefix property for a named subset, or record the first counterexample.
3. **Native boundary.** Classify builtins and extension signatures, including partial application; test missing metadata.
4. **Inference.** Track latent effects through callbacks, polymorphism and recursion. Test the positive and negative examples above.
5. **Interfaces.** Check imports and opaque ascription. Decide how handwritten signatures express nested effects before committing to one arrow.
6. **Syntax and diagnostics.** Check `!` at definitions and uses; align the grammar, formatter and editor tooling.
7. **Library migration.** Keep `List` pure, add sequential `Std.Eff` operations and test ordering and failure behavior before migrating callers.
8. **Implementation evidence.** Compare inferred classifications with recorded events, including refused operations. Report coverage separately from the model proof.

These are review boundaries, not approved implementation work or release commitments.
