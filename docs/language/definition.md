# Hiko Language Definition — Draft

Status: **first draft, incomplete**. This is the entry point for the future formal Hiko specification. For now, it states the scope and points to the current source-of-truth docs.

## Purpose

This document should eventually answer three questions:

1. What Hiko syntax is valid?
2. How is valid Hiko source typed?
3. What does a well-typed Hiko program do at runtime?

## Current source of truth

Until this draft is expanded, use:

- [`hiko.ebnf`](hiko.ebnf) for the grammar snapshot.
- [`modules.md`](modules.md) for module semantics.
- [`effects.md`](effects.md) for migration from removed local effects.
- [`error-handling.md`](error-handling.md) for recoverable error conventions.
- [`numerics.md`](numerics.md) for numeric behavior.
- [`sml-deltas.md`](sml-deltas.md) for deliberate SML divergences.
- [`../architecture/runtime.md`](../architecture/runtime.md) for process/runtime behavior.
- [`../architecture/vm.md`](../architecture/vm.md) for the VM/runtime boundary.
- [`../verification/verification.md`](../verification/verification.md) for bytecode verifier coverage, tests, and the `specs/` formal-model inventory.
- The Rust implementation and tests when docs and code disagree.

## Type syntax

Names such as `Int` and `M.Box` start uppercase in type positions. Lowercase
identifiers are type variables, as in `val id : a -> a = fn x => x`.
`List(a)` and `Result(a, e)` apply named types to one or more arguments;
`type Box(a) = a * Unit` binds the type parameter `a`. A named type without
arguments must have arity zero. Atoms bind tighter than products, and `->`
binds last and associates to the right. `List({ name : String })` is valid.

Type aliases and datatype payloads can use only variables bound by their
declaration head. Signature `val` specs and ordinary annotations infer free
variables independently; annotations do not bypass the value restriction.
Legacy ticked variables and postfix applications
are rejected. In type positions alone, lowercase primitive spellings and
`list`, `pid`, `option`, `result`, `natural`, and `positive` are reserved so typos don't become
unintended variables.

A type import such as `import Std.Result (type Result, Ok)` exposes `Result`
in type positions and `Ok` in value and pattern positions. It does not
expose `Err` unqualified. See [imports](imports.md) and the [grammar](hiko.ebnf).

## Aliases and nominal types

Use an alias to name an existing type. Use a datatype to prevent two kinds
of values from being mixed, even when both contain an integer.

```sml
type Count = Int
datatype UserId = UserId of Int
datatype OrderId = OrderId of Int

val count : Count = 42
val owner = UserId count
fun user_id_to_int (UserId n) = n
val number = user_id_to_int owner
```

`Count` and `Int` are interchangeable. In `datatype UserId = UserId of Int`,
**the first `UserId` names the type; the second names the constructor**.
The constructor takes an `Int` and produces a `UserId`. In a pattern, the same
constructor unpacks the integer. The function accepts neither `42` nor
`OrderId 42`: each datatype declaration introduces a distinct identity.

A public constructor still accepts `UserId 0`. Compare the
[public identifiers](../../examples/language-design/domain/identifiers.hml)
with the [validated identifiers](../../examples/language-design/domain/validated_identifiers.hml).
The latter use [opaque ascription](modules.md#ascription-semantics) to hide
the constructor. [`UserId.create`](../../src/Domain/UserId.hml) checks positivity;
opacity alone does not check it.

## Integer subranges (#315, phase 1)

Only an alias without parameters can declare an inclusive subrange:

```sml
type Octet = Int range 0 .. 255
fun octet n = case n of b in Octet => Ok b | bad => Err bad
```

The example assumes `import Std.Result (Ok, Err)`. The word `range` is contextual.
The dots must be adjacent. Each bound is a decimal integer (optional `~`),
`Int.min` or `Int.max`. These last two spellings are bounds, not term lookups.
Use `Int.min` for the least signed 64-bit value. Equal bounds are valid;
reversed bounds are not. See [numeric policy](numerics.md#integer-subranges).

A range case has exactly two arms. The first names a variable and a visible
range type, possibly qualified. The fallback binds the original value or uses
`_`. This test is not a general pattern or a type annotation. The scrutinee
is evaluated once and only the success binder receives the narrower type.

## String templates

`$"..."` builds a string from literal text and named string values
([grammar](hiko.ebnf)):

```sml
val path = $"{staging}/hour={hh}"   (* staging ^ "/hour=" ^ hh *)
```

- A hole `{name}` holds one value name that starts with a lowercase letter.
  Keywords, qualified names, whitespace and expressions are errors. The name resolves like a plain reference and must have type
  `String`; there is no implicit conversion.
- Only a raw `{` or `}` is structural. Escapes keep their string meaning and
  are always text (`\x7B` is `{`); `{{` and `}}` are literal braces. A lone
  brace is an error. `$` must touch the opening quote.
- A template lowers to a balanced `^` tree (a single hole to `name`
  annotated as `String`), which counts against the nesting limit.
- An unknown or non-string hole is reported at the hole name; a type error
  about the template's use, at the whole template.
- The formatter keeps a template exactly as written.

## Closed records

A record has an exact set of named fields. Use `=` in literals and patterns,
and `:` in types. For example:

```sml
type BucketInfo = {name : String, region : String}
val bucket : BucketInfo = {region = "west", name = "events"}
fun bucket_name (b : BucketInfo) = b.name
```

Labels start with a lowercase ASCII letter and may continue with letters,
digits or underscores. Labels cannot repeat. Comma-separated fields allow no
trailing comma; `{}` is an empty record, distinct from `()`. The limit is 255
fields. Type aliases do not create a new identity, and records are not tuples.
Field order does not affect the type or pattern, but a literal evaluates each
field expression exactly once, in written order. Record equality requires
that all field types admit equality. The formatter preserves comment-bearing
record literals, patterns and types verbatim.

Projection associates left and binds tighter than application:
`f r.child.name` means `f (r.child.name)`. In `S3.default_bucket.name`, the
first lowercase segment ends the qualified value path; `.name` projects from
that value. `(f x).name` projects from the return value. The receiver's full
shape must be known at projection; annotate the receiver if it is not. Dot
access does not open opaque or datatype-wrapped values. Records have no
partial patterns, row polymorphism, punning or update syntax.

## First specification outline

The first complete version should cover:

1. Program structure
2. Lexical syntax
3. Core expressions and declarations
4. Types and type inference
5. Pattern matching and exhaustiveness
6. Modules
7. Dynamic evaluation semantics
8. Process/runtime transitions
9. Builtin basis and implementation-defined behavior

## Relationship to `specs/`

This Definition should describe the intended language and runtime semantics. The [`../../specs/`](../../specs/) directory contains executable formal models for selected high-risk parts of those semantics, especially process lifecycle, scheduling, cancellation, `wait_any`, and numeric-width behavior.

The models are evidence and regression tools, not a replacement for this Definition. Absence of a model does not mean absence of semantics.

## Key rule

Async, I/O, scheduling, and cancellation are runtime transition semantics.
