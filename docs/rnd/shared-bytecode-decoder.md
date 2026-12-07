# Shared bytecode decoder

**Proposal only.** Implementation depends on [#293](https://github.com/vectorian-rs/hiko/pull/293)
landing. Refresh the baseline against `main` and obtain approval on the
implementation issue before changing code.

## Why

#293 consolidates the tooling readers in `hiko_compile::disasm`, but the
[VM verifier](../../crates/hiko-vm/src/verify.rs) still parses its own operands.
The [register translator](../../crates/hiko-vm/src/vm/register.rs) calls the
verifier's chunk decoder again after verification and rereads some operands.
These paths should agree on how to read an instruction, without making
successful decoding a substitute for verification.

## Three layers

1. **Decode (`hiko-compile`).** Extract the byte reader and opcode/operand
   layout from `disasm` into a shared, formatting-independent decoder. Decode
   one instruction at a time into typed operands and start/end offsets. Reject
   unknown opcodes, truncated operands and invalid encoding discriminants.
   For example, read handler-clause flags as exact values, not a bitmask:
   zero and the provider flag are valid; other values are not. Report the
   instruction offset and cause; do not resolve program-table references here.
2. **Verify (`hiko-vm`).** Consume the decoded instructions. Keep constant,
   slot, function, capture, effect and arity checks, branch/handler boundary
   validation, and control-flow stack checks in the verifier. Validate
   structure and references even in unreachable instructions, as today.
   Preserve the public verification entry points and diagnostic context. A
   decoded chunk is not a verified program.
3. **Consume.** The CLI formats and analyzes the shared decoded instructions;
   disassembly does not require full VM verification. The register translator
   consumes verified chunk metadata and typed operands, not raw operand
   bytes. Translate a chunk only after it verifies, and publish no runnable
   code for a failed program. Release the decoded data after translation;
   stack-only loads must not retain a second representation. Keep the
   translator's existing fallback for unsupported code.

## Scope and acceptance

- **A1 — Single layout reader.** The CLI, verifier and register translator
  have no separate operand-layout parser. Tests cover instruction boundaries
  and each variable-length operand family. Keep runtime stack dispatch as-is;
  the change concerns tooling and program load, not execution-loop reads.
- **A2 — Verification parity.** Compare verifier outcomes on the existing
  valid and invalid corpora before and after the change. Cover truncated and
  invalid encodings, bad references, invalid branch destinations, and stack
  disagreements; preserve rejection and actionable diagnostics. The CLI may
  reject malformed encodings it previously tolerated, but its valid-input
  output and exit behavior stay unchanged.
- **A3 — Runtime parity.** Keep emitted bytes, source spans, register fallback,
  execution results, and resource/work accounting unchanged. Run the existing
  call-path corpus and stack/register equivalence checks. No new dependencies,
  opcode or serialization changes, VM dispatch changes, or persistent cache.
- **A4 — Load-time cost.** Confirm one decode per chunk on the VM load path,
  including with `register-vm`. Check what data is allocated and retained on
  both load paths; avoid buffering both a full-program decode and a full
  verification copy. Record untimed decode counts and ownership/lifetime
  evidence. Make no throughput or peak-memory claim from those checks.

Run focused compiler, verifier, register and CLI tests, lint, locked workspace
suites with default and all features, and exact-head CI. Review the verifier
boundary and the load-time allocation path explicitly. The existing
[verification contract](../verification/verification.md) remains in force.
