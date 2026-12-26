# Hiko: System Map

Use the crate table to find the owner of a change. Follow the pipeline to
see which representation the next stage receives.

## Crates

| Crate | Responsibility |
|---|---|
| `hiko-syntax` | Lexer, parser, AST, formatter/pretty-printer, desugaring (including flattening `structure`/`signature`), constant folding |
| `hiko-types` | Hindley-Milner inference with the value restriction, exhaustiveness and redundancy checks |
| `hiko-compile` | Bytecode compiler, opcode set (`op.rs`), chunk format, import loading |
| `hiko-vm` | Bytecode verifier, stack VM, GC, builtins, `VMBuilder`, run config, single-threaded and threaded runtimes |
| `hiko-std-native` | Rust engines for filesystem traversal, counted I/O, HTTP, exec, JSON DOM decoding, regex and dates. No VM dependency. |
| `hiko-builtin-meta` | Builtin names, type signatures, and domain metadata shared by the type checker, compiler, and VM |
| `hiko-common` | Shared raw helpers (hashing, HTTP, and similar) used by the VM and CLI |
| `hiko-cli` | `hiko` command: `run`, `check`, `fmt`, `install`, `lock`, `hash`, `inspect-work`, `disasm`, `probe`, `modules`, `build-vm` |
| `hiko-docgen` | Static documentation generator for published Hiko libraries |
| `tree-sitter-hiko` | Tree-sitter grammar for editors |

Other top-level directories: `libraries/` (Std and other package sources),
`tools/` (`run_all.hml`, the test runner, and file tool scripts), `examples/`, `benchmarks/`, `policies/` (run
policies), `specs/` (TLA+ and Quint models).

### Dependency graph

```
hiko-cli ──→ hiko-vm ──→ hiko-compile ──→ hiko-types ──→ hiko-syntax
                │              │               │
                └──────────────┴───────────────┴──→ hiko-builtin-meta

hiko-vm ──→ hiko-std-native ──→ hiko-builtin-meta, hiko-common (HTTP)
hiko-common  ←── hiko-cli, hiko-vm, hiko-compile, hiko-docgen
```

## Pipeline

```
source (.hml)
  → lex, parse                       hiko-syntax
  → desugar, flatten modules         hiko-syntax/desugar.rs
  → constant fold                    hiko-syntax/constfold.rs
  → type inference, pattern checks   hiko-types
  → bytecode generation              hiko-compile
  → bytecode verification            hiko-vm/verify.rs
  → execution                        hiko-vm (VM + runtime)
```

Modules exist only at compile time: structures are flattened into mangled
top-level names before inference, so the VM has no module representation. See
[modules.md](../language/modules.md).

### What changes at each stage?

**Parsing.** The handwritten recursive-descent parser groups expressions by
precedence. From loose to tight, the main levels are pipeline, `orelse`,
`andalso`, comparison, cons, addition, multiplication, unary operations,
application and postfix expressions. See [the expression parser](../../crates/hiko-syntax/src/parser/expr.rs).

**Desugaring.** The compiler removes grouping parentheses, lowers `andalso`,
`orelse` and `not` to conditionals, and rewrites `x |> f` as `f x`.
[Desugaring](../../crates/hiko-syntax/src/desugar.rs) rewrites nonempty list
patterns as nested `::` patterns. A list expression such as `[1, 2, 3]` stays
flat through [type inference](../../crates/hiko-types/src/infer/expr.rs).

**Type and pattern checks.** Algorithm W uses an occurs check to reject infinite
types. The SML value restriction limits generalization at `val` bindings to
syntactic values. The pattern checker uses Maranget’s usefulness test: a clause
is redundant if it covers no new value. A match is exhaustive if adding a
wildcard would cover no new value either.

**Compilation.** The compiler emits the [same bytecode](../../crates/hiko-compile/src/compiler/tests.rs#L1170-L1185)
for `[1, 2, 3]` and `1 :: 2 :: 3 :: []`. It tests a pattern before
binding its variables. It tracks tail positions through `if`, `case` and `let`
so `TailCall` can reuse the current frame. The [opcode definitions](../../crates/hiko-compile/src/op.rs)
list the instructions.

**Execution.** The stack VM keeps values in `Vec<Value>` and frames in
`Vec<CallFrame>`. A 16-byte `Copy` value can refer to an arena object by a
`GcRef(u32)` index. Marking uses a worklist rather than recursive calls.
The collector reuses free slots and adjusts the collection threshold.

Set heap and fuel limits with `VMBuilder` or a run configuration. The stack
limits are fixed: `hiko_vm::DEFAULT_MAX_STACK_SLOTS` and
`hiko_vm::DEFAULT_MAX_CALL_FRAMES` each allow 65,536 entries.
