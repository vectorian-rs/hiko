# Hiko: System Map

Orientation for the repository: what each crate does, how they depend on each
other, and how a script goes from source to execution. Details live in the
linked documents; this page avoids counts and line numbers because they go
stale.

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

## Where to find details

| Topic | Source of truth |
|---|---|
| Language surface, types, operators | [project-state.md](../project/project-state.md), [sml-deltas.md](../language/sml-deltas.md), [hiko.ebnf](../language/hiko.ebnf) |
| Value representation, VM ownership, process creation cost | [vm.md](vm.md), [rust-memory-layout.md](rust-memory-layout.md) |
| Processes, scheduling, async I/O, cancellation | [runtime.md](runtime.md) |
| Limits, `run_slice`, GC behavior | [execution-bounds.md](execution-bounds.md) |
| Builtins and their signatures | [builtins.md](../builtins/builtins.md), `crates/hiko-builtin-meta` |
| Builtin domains, feature gates, `VMBuilder` policy | [builtin-domains.md](../builtins/builtin-domains.md) |
| Host-work and I/O accounting | [accounting-matrix.md](../builtins/accounting-matrix.md) |
| Run config files and `build-vm` | [README](../../README.md), [full-builtin-run-config.example.toml](../builtins/full-builtin-run-config.example.toml) |
| Native host handles | [host-handles.md](host-handles.md) |
| Extensions (GitHub, AWS) | [extensions.md](extensions.md) |
| Imports, lockfile, package cache | [imports.md](../language/imports.md) |
| Verifier and formal models | [verification.md](../verification/verification.md) |
| Migration from local effects | [effects.md](../language/effects.md) |
