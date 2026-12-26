# Builtins and capabilities

A compiled builtin is not necessarily permitted. Check the build feature and
the runtime grant separately. Proposed keys do not grant access.

| Question | Page |
| --- | --- |
| What does a builtin accept and return? | [Signatures and behavior](builtins.md) |
| Which module, feature and policy key own a name? | [Checked inventory](builtin-audit.md) |
| How do Cargo features and `VMBuilder` grants interact? | [Domain rules and Rust layout](builtin-domains.md) |
| What does a call charge against each limit? | [Accounting coverage and gaps](accounting-matrix.md) |
| How do I set limits and grants? | [Example run configuration](full-builtin-run-config.example.toml) |
| What would a Parquet API expose? | [Design proposal](parquet.md). Verify support in code. |

When changing a builtin, check the signature and domain rules. Update the accounting matrix.
