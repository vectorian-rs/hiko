# Canonical type syntax

**Proposal, not implemented.** [#287](https://github.com/vectorian-rs/hiko/issues/287)
specifies a future source-syntax cutover. The [current grammar](../language/hiko.ebnf)
still uses lowercase built-in names, ticked variables and postfix application.
The examples below show proposed syntax. Records and dot access are separate
work ([#286](https://github.com/vectorian-rs/hiko/issues/286)).

## Names and grammar

Named types start with an uppercase ASCII letter; use PascalCase in source.
Type variables start with a lowercase ASCII letter and have no tick. Both
allow letters, digits and underscores after the first character; keywords
are not identifiers. The first letter distinguishes a named type from a
variable without looking at imports.

```ebnf
type          ::= product [ "->" type ] ;
product       ::= atom { "*" atom } ;
atom          ::= lower_ident
                | type_path [ "(" type { "," type } ")" ]
                | "(" type ")" ;
type_path     ::= upper_ident { "." upper_ident } ;
type_head     ::= upper_ident [ "(" lower_ident { "," lower_ident } ")" ] ;
```

`type_head` replaces the name and parameter list in `type`, `datatype` and
abstract signature `type` declarations. A parameter list is nonempty;
`type Alias() = Int` is a syntax error. A named type reference without an
argument list must have arity zero. `String` is valid; `List` needs one argument.
`List()` is a syntax error, not a way to refer to an unapplied type constructor.
`String(Int)` and `List(Int, String)` fail arity checking. Unknown uppercase
paths fail type lookup; a lowercase variable cannot be applied (`item(Int)`).

| Binding, tightest first | Example | Interpretation |
| --- | --- | --- |
| Type atom | `List(a * b)` | One argument, the product `a * b` |
| Product `*` | `a * b -> c` | `(a * b) -> c` |
| Arrow `->` | `a -> b -> c` | `a -> (b -> c)` |

Parentheses after a type path delimit arguments; standalone parentheses group
one type. No extra grouping is needed in `List(a * b)` or `Box(a -> b)`.
`List(a) * b` is a product outside the application. `(a, b)` is not grouping:
write `a * b` for a product or `Dict(a, b)` for two type arguments.

Value and pattern syntax do not change. `Some x` remains value application.
`String` in a type position can denote the built-in type while `String.length`
in an expression resolves through a module. `List.map` does not refer to the
`List` type constructor. A qualified reference such as `M.Box(item)` names
an exported type, not a new identity; export ownership, alias transparency,
and opaque or nominal type identity are unchanged. Standard-library types
remain where they are exported today, even when examples use a short name.

## Binding and generalization

```sml
type Box(item) = item * Unit
datatype Choice(left, right) = Left of left | Right of right

signature TOOLS = sig
  type Box(item)
  val map : (item -> out) -> Box(item) -> Box(out)
end
```

| Construct | Scope and generalization |
| --- | --- |
| Type alias | The head binds variables in the RHS. Duplicate binders and unbound RHS variables are errors. |
| Datatype | The head binds variables across its constructor payloads, including recursive references. The same duplicate and unbound checks apply. |
| Abstract signature type | The head declares parameter names and arity; those names do not bind variables in the following specs. |
| Signature `val` spec | Each spec has its own variables; the exported scheme quantifies its free variables. Signature matching stays unchanged. |
| Expression or pattern annotation | Each annotation has its own variables. A name repeated within that type refers to the same variable. Matching spellings in different annotations do not by themselves relate the types. |
| `val`, `val rec`, `fun` (top-level or local) | The existing inference rules decide what generalizes. In particular, ordinary `val` keeps the value restriction, and recursive bindings remain monomorphic during inference of the group. |
| Effect payload | Closed, as today: no free type variables. |

For example, `val id : item -> item = fn x => x` relates input and output
within that annotation. An inner `val local_id : item -> item = fn x => x`
inside `let` starts a fresh annotation; spelling `item` does not refer to
an outer annotation. Unification can still relate types through value uses.
Writing a type variable in an annotation does not bypass the value restriction.
No explicit quantifier, new equality constraint, or change to effect inference
is proposed.

## Case diagnostics

The following lowercase spellings are rejected **only in type-variable
positions**, including parameter binders. In a type expression, point to the
token and suggest the named type (`use String instead of string`). At a
binder, ask for a different variable name; `String` is not a valid binder.

| Current spelling | Proposed named type | Arity |
| --- | --- | --- |
| `int`, `float`, `word` | `Int`, `Float`, `Word` | 0 |
| `bool`, `string`, `char` | `Bool`, `String`, `Char` | 0 |
| `unit`, `bytes`, `rng` | `Unit`, `Bytes`, `Rng` | 0 |
| `list`, `pid` | `List`, `Pid` | 1 |
| `option` | `Option` | 1 |
| `result` | `Result` | 2 |

This is a fixed diagnostic list, not a rule derived from imported types. It
covers the nine primitive spellings in [`ty.rs`][types], the built-in `list`
and `pid`, and the standard `option` and `result`. A suggestion changes the
spelling; it does not import a name or supply its type arguments. Other
lowercase identifiers are valid variables wherever implicit variables are
allowed, including a one-use variable in `ignore : item -> Unit`. The value
binding `val list = []` and future projection `bucket.string` stay legal.

`type Pair(a, a) = a * a` fails for a duplicate binder.
`type Box(a) = List(b)` fails for unbound `b`.

## Cutover checklist

Use one repository-wide cutover. No dual grammar, public codemod or deprecation
window. Before the implementation PR:

- Inventory declarations, uses and exports in scripts, packages, builtins,
  extensions, examples and fixtures. Resolve collisions before rewriting;
  review `String`/`List` as both module and type names and the internal
  primitive reservations in [`ty.rs`][types]. Preserve source ownership,
  protected Option identity and existing VM encodings, not old source names.
- Check the annotation boundaries above against [`infer.rs`][infer] and add
  old/new typing parity fixtures, including local bindings, signature export,
  wrong arity, effect payloads and qualified imported types. Keep diagnostics
  and work limits intact.
- Update the maintained reference, grammar, compiler, formatter and generated
  tree-sitter artifacts together. Test compiler/editor grammar agreement and
  formatter round trips on positive and negative syntax controls.
- Migrate callers, generated docs and source pins. Run focused tests, lint,
  locked default and all-feature workspace suites, and exact-head CI before
  requesting maintainer review.

## Separate follow-up: function return annotations

**Proposed, not part of the type-syntax cutover.** Today, annotate a body
(`fun double x = (x + x : int)`) or a whole function value. After the cutover,
allow an optional `: type` after the arguments and before `=` in a `fun`
clause. The colon annotates the result of supplying all the clause's
arguments, not the last argument. Use `(x : T)` to annotate an argument.

```sml
fun double x : Int = x + x
fun greet (name : String) : String = "Hello, " ^ name
fun add_base base : Int -> Int = fn n => base + n

fun nonzero 0 : Bool = false
  | nonzero n = true
```

```ebnf
fun_clause ::= atom_pat { atom_pat } [ ":" type ] "=" expr ;
```

- A clause annotation checks its body like `(body : T)`; it is not a new
  inference rule. An arrow in `T` can describe a function returned by the
  body. A mismatch points to the clause body; a malformed annotation or
  unknown type points to the offending syntax in the annotation.
- Each clause can omit the annotation or write its own. Clauses still share
  one inferred result, so incompatible annotated or unannotated bodies fail.
  Each annotation has the same variable scope as an expression annotation.
  Reusing a type variable name in a parameter annotation does not bind it in
  the result annotation. Use a whole-function type to relate those positions
  explicitly.
- Preserve the clause annotation in the surface syntax for formatting and
  editing. Reuse existing annotation checking after lowering; preserve
  recursion, generalization, effect checking, tail position and evaluation.
  No VM change, explicit type arguments, or return syntax for `fn` is proposed.

**Implementation acceptance:** test inferred and annotated functions, curried
and function-valued returns, mixed annotated/unannotated clauses, incompatible
clauses, recursion, and annotation-variable scope. Check diagnostic spans,
compiler/Tree-sitter agreement, formatter round trips, and parity with the
body-annotation form. Implement in a separate PR after the type cutover, with
its own approved issue and normal workspace verification.

[types]: ../../crates/hiko-types/src/ty.rs
[infer]: ../../crates/hiko-types/src/infer.rs
