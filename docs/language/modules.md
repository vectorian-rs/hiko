# Modules in Hiko

## Current Status

Hiko now has a **minimal module system**.

Implemented:

- top-level `signature`
- top-level `structure`
- opaque ascription `:>`
- transparent ascription `:` (see [Ascription Semantics](#ascription-semantics))
- qualified names like `Box.make` and `Json.JObject`

Not implemented:

- `functor`
- `open`
- `where type`
- sharing constraints
- first-class modules
- nested modules inside `struct ... end`

This is deliberate. Hiko currently treats modules as a **single top-level namespace layer**, not as a full recursive module language.

## Imported nominal identity

Imported nominal types and binding storage belong to their
resolved owner/source/declaration, not just their structure/member spelling.
Two packages' private `Box.T` types coexist without becoming interchangeable.
Repeated imports, diamonds and `Proj`/published-name aliases of the same source
reuse its identity and initialization. Diagnostics retain source spellings;
when distinct types in one mismatch share a spelling, their resolved source
origins disambiguate them (for example `Box.T (Acme.Box)` versus
`Box.T (Other.Box)`). Private compiler IDs are not source-level names.

Native signatures returning the Hiko `Option.Option` type use a compiler-owned ABI identity.
Only the catalog-resolved `Std.Option`, after validation of its one parameter
and `None` tag 0 / `Some` tag 1 with that parameter as payload, gets this identity.
An unrelated source defining `Option.Option` does not. Import `Std.Option`
explicitly to use the constructors or name `Option.Option`. Use
`import Std.Option (type Option)` for `Option(a)`; the re-spelling does not
change its representation or grant raw-builtin privilege.

## What The Current Model Is For

A constructor can be re-exported with an explicit alias, for example
`val JInt = Json.JInt` inside a structure after `import Std.Json`. The right side must name an
existing constructor and the alias must be new. The alias keeps the original
nominal type, constructor tag and pattern behavior; it does not introduce a
second datatype. A separate `type Json = Json.Json` re-exports the type.

The module system is there to solve two practical problems:

- **namespacing**
- **representation hiding**

That is enough for APIs like:

```sml
signature LIST = sig
  val fold : (a * b -> b) -> b -> List(a) -> b
end

structure List : LIST = struct
  fun fold f acc xs =
    case xs of
        [] => acc
      | x :: rest => fold f (f (x, acc)) rest
end
```

and for opaque abstractions like:

```sml
signature BOX = sig
  type T
  val make : Int -> T
  val get : T -> Int
end

structure Box :> BOX = struct
  datatype T = Box of Int
  fun make x = Box x
  fun get (Box x) = x
end
```

Outside the structure:

- `Box.T` exists
- `Box.make` and `Box.get` are usable
- the concrete representation of `Box.T` is hidden

## Syntax

### Signature

```sml
signature LIST = sig
  val fold : (a * b -> b) -> b -> List(a) -> b
end
```

### Structure

```sml
structure List = struct
  fun fold f acc xs =
    case xs of
        [] => acc
      | x :: rest => fold f (f (x, acc)) rest
end
```

### Ascription With `:`

```sml
structure List : LIST = struct
  fun fold f acc xs = acc
end
```

This is transparent ascription: the signature filters the structure's names,
but its type definitions stay visible. See [Ascription Semantics](#ascription-semantics).

### Opaque Ascription

```sml
structure Box :> BOX = struct
  datatype T = Box of Int
  fun make x = Box x
  fun get (Box x) = x
end
```

### Qualified Access

```sml
val sum = List.fold (fn (x, acc) => x + acc) 0 [1, 2, 3]
val b : Box.T = Box.make 1
```

## Semantics

In Hiko, modules are **compile-time only**.

- they do not have a VM/runtime representation
- qualified names are resolved in the front end
- structures are flattened before inference and code generation

This keeps the runtime simple and matches Hiko’s general design: abstraction belongs in the language front end, not in the VM.

### Ascription Semantics

Ascribing a signature to a structure does two things:

- **checking**: every `val` in the signature must exist in the structure with a
  compatible type, otherwise compilation fails
- **filtering**: names that the signature does not list are hidden outside the
  structure

Both `:` and `:>` do this. They differ, as in SML, in what a `type t` in the
signature means outside the structure:

- **opaque** (`:>`): `t` is **abstract**; its definition is hidden.
- **transparent** (`:`): `T` stands for the structure's own definition, so
  equalities such as `t = int` stay visible.

Elaboration is in `signature_assertions` in
`crates/hiko-syntax/src/desugar/signature.rs`. For example:

```sml
signature COUNTER = sig
  type T
  val zero : T
end

structure C : COUNTER = struct
  type T = Int
  val zero = 0
end

val n = C.zero + 1   (* accepted: C.t = int is visible *)
```

With `structure C :> COUNTER`, the same `C.zero + 1` is a type error, because
`C.t` is abstract.

## Deliberate Limits

### No Functors

Hiko does not need functors yet.

The practical use case for `MakeSet` / `MakeMap` can be handled with:

- ordinary modules
- opaque types
- explicit comparator-passing at the value level

That avoids importing higher-order module complexity.

### No Nested Modules

Nested modules are part of SML and OCaml, but Hiko does not need them yet.

For now, one top-level module layer is enough:

- `List`
- `Queue`
- `Http`
- `Generator`

If internal organization becomes painful later, this can be revisited. Right now it is better treated as **out of scope** than as an unfinished promise.

## Imports And Packages

Std names public types so they make sense when imported alone. A primary
value type usually shares its module's name: `import Std.Dict (type Dict)`
lets callers write `Dict(Int)` instead of `Dict.Dict(Int)`. Use descriptive
names for distinct concepts, such as `Random.Generator`, `Log.Level` and
`Log.Logger`. Use built-in types such as `Bytes` directly. This convention
does not restrict names in user modules.

Modules provide namespacing and abstraction inside a program. Composing
programs from files and packages uses `use` and `import`, described in
[imports.md](imports.md).
