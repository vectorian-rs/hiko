# What can Hiko borrow from Roc?

Hiko already distinguishes [aliases from nominal types](../language/definition.md#aliases-and-nominal-types).
The useful change to consider is a shorter declaration, not a new kind of type.

## One constructor with the same name

**Proposal only.** `datatype UserId of Int` would mean exactly
`datatype UserId = UserId of Int`. Both would use `UserId 42` to construct a
value and `UserId n` to match it. No generated accessors, implicit conversions
or representation changes are proposed.

Why not `datatype UserId = Int`? The [grammar](../language/hiko.ebnf) puts a
constructor after `=`. The [parser](../../crates/hiko-syntax/src/parser/decl.rs)
reads `Int` there as a constructor with no payload, just as it reads `Pending`
in `datatype Status = Pending`. Using `of` after the type name would distinguish
the shorthand without looking up names in scope.

Before adopting it, check both spellings against the same construction,
pattern matching and wrong-ID examples. Keep the full form for a different
constructor name (`datatype UserId = Id of Int`) or multiple alternatives.

## Other lessons

| Roc idea | What it means for Hiko |
|---|---|
| [Opaque types and associated functions](https://www.roc-lang.org/tutorial/#nominal-types) | Keep validation and access together. [`UserId`](../../src/Domain/UserId.hml) already exports `create` and `value` but hides the constructor with `:>`. No new `opaque` keyword is needed for this example. |
| [Visible effects](https://www.roc-lang.org/docs/stable/langref/functions/) | [Draft #437](https://github.com/vectorian-rs/hiko/pull/437) explores checked `!` names with one source arrow. A pure `List.map` would reject a printing callback. The proposed `Eff.try_do!` would stop on the first error. This is not current Hiko behavior. |
| [Platforms](https://www.roc-lang.org/docs/stable/langref/platforms/) | Separate application logic from operations supplied by the host. In Hiko, [host authority](../architecture/extensions.md#native-host-authority) remains a separate check: neither a validated URL nor an effectful function name grants network access. |
| [Package boundaries](https://www.roc-lang.org/tutorial/) | Distinguish dependencies from names in scope. Hiko [imports](../language/imports.md) can expose a type without bringing its constructors into unqualified scope. To prevent construction even by qualified name, hide the constructor in the defining module. |
