# Hiko vs SML

Hiko keeps Core Standard ML's strict evaluation, curried functions,
Hindley–Milner type inference, algebraic datatypes and pattern matching.
It is not a drop-in SML implementation. The first changes you'll notice when
porting a script are how you write types, resolve names and run the program.

## Porting a function

In Standard ML, a function can select a field from a record like this:

```sml
type job = {name : string, done : bool}
fun jobName (j : job) = #name j
```

In Hiko, capitalize the type names and put the field after the record:

```sml
type Job = {name : String, done : Bool}
fun jobName (j : Job) = j.name
```

The annotation tells Hiko the complete set of fields. Adding another field
changes the record's type, even though `jobName` only reads `name`.

## Language differences

| In Standard ML | In Hiko |
| --- | --- |
| `'a list`, `int * string` | Write `List(a)` and `Int * String`. Named types start uppercase; type variables start lowercase. See [type syntax](definition.md#type-syntax). |
| `#name` and flexible record patterns such as `{name, ...}` | Use `j.name`. Patterns must account for the exact field set. Annotate the receiver if its shape is unresolved. See [closed records](definition.md#closed-records). |
| Overloaded arithmetic can default to `int` | Hiko doesn't default an unresolved operator. Write `fun add (x : Int) y = x + y` or otherwise fix the operand type within the declaration. See [numeric policy](numerics.md). |
| Recursive value bindings | Hiko accepts `val rec f = fn x => ...` with a single name and a function on the right. Use `fun` and `and` for mutually recursive functions. |
| `open` brings a structure's bindings into scope | Qualify names from a structure in the same file. For imported modules, use [selective imports](imports.md#import) to bring individual names into scope. |
| Structures, signatures and functors | Hiko supports structures, signatures, transparent (`:`) and opaque (`:>`) ascription. It omits functors, sharing constraints and `where type`. See [modules](modules.md). |

## Running a script

Use `import` rather than an interactive sequence of `use` commands. Project
imports such as `Proj.Util` resolve under `src/` without a lockfile pin.
Library imports such as `Std.List` use the project manifest and lockfile.

A successful type check does not grant access to the host. For example, the repository's
[core policy](../../policies/core.policy.toml) allows standard I/O but disables
filesystem, HTTP and command execution. See [run config files](../../README.md#run-config-files).

Two Hiko features have no direct counterpart in Standard ML '97:

- **Local algebraic effects** (research). Hiko's `handle … with` handles
  operations, not SML exceptions. A provider answers at the request site;
  an abort clause unwinds to the handler. See [effects](effects.md).
- **Concurrent processes.** The runtime schedules processes and suspends them
  while they wait for children or I/O. A parent's effect handlers do not
  handle a child's operations. See [the runtime model](../architecture/runtime.md).

## Design policy

When SML leaves room for different interpretations, Hiko favors a rule that
can be stated in the [language definition](definition.md) and tested.

- **Problems avoided by restricting the language.** Closed records rule out
  unresolved flexible record types. Omitting functors and sharing constraints
  avoids the corresponding module elaboration problems. Revisit these choices
  only for a concrete use case.
- **Problems that still need tests.** Keep the value restriction consistent
  across local and top-level bindings. Reject unclear types rather than adding
  special inference rules for recursive bindings. Test generalization, opaque
  types, pattern coverage and redundant clauses when extending the language.
  New syntax needs explicit precedence and a single parse.

The references below give historical context for those choices. Differences
in syntax and runtime facilities are design choices, not defects in SML.

## References

- Andreas Rossberg, _Defects in the Revised Definition of Standard ML_:
  <https://people.mpi-sws.org/~rossberg/papers/sml-defects-2013-09-18.pdf>
- HaMLet:
  <https://people.mpi-sws.org/~rossberg/hamlet/>
- HaMLet S:
  <https://people.mpi-sws.org/~rossberg/hamlet/hamlet-succ-1.3.2S6.pdf>
- SML Family / Successor ML:
  <https://smlfamily.github.io/>
  <https://smlfamily.github.io/successor-ml/>
