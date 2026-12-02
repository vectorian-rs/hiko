# Builtins and Capability Documentation

Builtin surface, builtin-domain architecture, run-config policy, and proposed capability-backed features.

| File | Status | Summary |
|---|---|---|
| [`builtin-audit.md`](builtin-audit.md) | Checked inventory | Every registered name, feature/current policy leaf, intended module owner, inactive proposed key and primitive rationale. |
| [`builtins.md`](builtins.md) | Current reference | Builtin surface grouped by domain: I/O, conversions, strings, math, filesystem, path, HTTP, JSON, bytes, RNG, system, process, and testing. |
| [`accounting-matrix.md`](accounting-matrix.md) | Current audit | Resource-accounting coverage by builtin/domain: opcode fuel, host work, I/O bytes, heap/memory, host resources, and known follow-ups. |
| [`builtin-domains.md`](builtin-domains.md) | Current architecture policy | Builtin domain categories, compile-time Cargo feature gates, runtime `VMBuilder` policy gates, Rust layout conventions, and naming stability. |
| [`full-builtin-run-config.example.toml`](full-builtin-run-config.example.toml) | Example config | Example builtin-granular run config covering limits and capability policy. |
| [`library-outcomes/index.md`](library-outcomes/index.md) | Proposal/design-only | Per-export Option/Result contracts for #272, including helpers, aliases, native boundaries and validation cases; not implemented APIs. |
| [`parquet.md`](parquet.md) | Proposal/design-only | Proposed Parquet API, schema/value mapping, display surface, capability model, implementation shape, and open questions. |

## Recommended use

- Adding or changing a builtin: read [`builtins.md`](builtins.md), [`builtin-domains.md`](builtin-domains.md), and update [`accounting-matrix.md`](accounting-matrix.md).
- Changing run configs or capability gates: read [`builtin-domains.md`](builtin-domains.md) and [`full-builtin-run-config.example.toml`](full-builtin-run-config.example.toml).
- Parquet-specific work: read [`parquet.md`](parquet.md), then verify implementation status in code.
