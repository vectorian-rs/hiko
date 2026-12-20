# Research and Design Notes

Experimental ideas and design sketches that are not necessarily implemented.

| File | Status | Summary |
|---|---|---|
| [0.8 release audit](2026-12-release-audit.md) | Dated findings | Public types, ten scripting tasks, policy probes and release gaps at 92a39f7. |
| [`rust-source-layout.md`](rust-source-layout.md) | Partially implemented | Merged Rust module splits and remaining proposals by crate (#339). |
| [`type-syntax.md`](type-syntax.md) | Proposal, not implemented | Uppercase named types, bare type variables, prefix application, and a single repository-wide cutover (#287). |
| [`code-mode-bytes.md`](code-mode-bytes.md) | CLI experiment and proposal | Read binary files without a shell on macOS and Linux; test narrow grants and design bounded positional reads. |
| [Collection key design](collection-key-design.md) | Proposal, not implemented | Add signed Int keys to Dict and Set while preserving key constraints, ordering, snapshots and Fiber transfer (#406). |
| [`thread-per-core.md`](thread-per-core.md) | Research proposal | Compare one shared scheduler with independent scheduler groups at a fixed VM worker count, before testing CPU affinity, work stealing or alternative I/O backends. |
| [Code Mode strings](code-mode-strings.md) | Investigation and runnable task | Test interpolation, literal backslashes and structured search requests on macOS and Linux. |
| [`agent-scripting.md`](agent-scripting.md) | R&D/design-only | Sketch for using Hiko as a typed, policy-limited scripting layer for coding agents. |
| [`2026-12-code-mode.md`](2026-12-code-mode.md) | Research snapshot and proposal | Code Mode evidence, a Hiko compiler and policy probe, and a cross-language agent benchmark design. |
| [`code-mode-benchmark.md`](code-mode-benchmark.md) | Runnable public example | One Hiko decision, six paired queues and a guide experiment. No model results. |
| [`json-reader.md`](json-reader.md) | Experimental forward reader | Borrowed/owned jiter frontends and default-off `Std.JsonReader`; source-preserving value copies, explicit validation, native admission and one separate runtime grant (#264–#266). |
| [`json-reader-evaluation.md`](json-reader-evaluation.md) | Untimed evaluation/protocol | Equivalent text/ADT/reader fixtures, phase/work/storage accounting and a separate unapproved timing gate (#266). |
| [`json-document.md`](json-document.md) | Proposal, not implemented | Native-backed JSON: indexed access, exact numbers, GC/view ownership, resource accounting, compatibility and approval-gated delivery (#256). |
| [`json-document-comparison.md`](json-document-comparison.md) | Source-backed design review | RFC/ECMA and Python, JavaScript/V8, Go, Rust and .NET comparison; parser-profile, conformance, indexing and reuse gates (#256). |
| [`library-outcomes/index.md`](library-outcomes/index.md) | Partly implemented: List/Option/Result (#279) | Changed Std/extension exports for #272: Option/Result signatures, rules, native boundaries and test case families. |
| [`native-extension-contracts.md`](native-extension-contracts.md) | Proposal | Resource bounds for trusted native extensions, with offline checks for partial transfers, cancellation and cleanup. |
| [`effects-design.md`](effects-design.md) | R&D/design-only | Effects as capability requests, proposed syntax and effect rows, implementation strategies A to F, comparisons with OCaml 5, Koka, Eff, Frank, Links, and Haskell, staging plan, open questions. |
| [`iac-demo.md`](iac-demo.md) | R&D/design-only | Infrastructure-as-code demo sketch covering Dhall, Hiko, provider builtins, changesets, state commits, state store, and command flow. |
| [`2026-06-vm-performance-investigation.md`](2026-06-vm-performance-investigation.md) | Dated investigation (2026-06) | Filesystem benchmark vs Python: per-file I/O policy overhead and VM bytecode density in list pattern matching, with proposed fixes. |
| [`2026-11-perceus-reuse.md`](2026-11-perceus-reuse.md) | Dated analysis (2026-11) | Perceus-style reference counting with reuse for Hiko (#154): cycles, processes, compiler and verifier, cost model; recommends no-go for now and a narrow reuse experiment after #153. |
| [`2026-11-register-vm-plan.md`](2026-11-register-vm-plan.md) | Plan (2026-11) | Register VM for Hiko (#155), the last task of the performance series: expected gain, cost, staging by load-time translation of verified stack bytecode with equivalence fuzzing, and work-limit accounting. |
| [`2026-11-register-vm-design.md`](2026-11-register-vm-design.md) | Design (2026-11) | Register VM design for review (#155): registers are the existing stack slots, an enum instruction set decoded once, translation by virtualizing the operand stack, mixed execution with the stack VM, equivalence fuzzing, work-weighted accounting, staging. |
| [`2026-11-type-inference-chains.md`](2026-11-type-inference-chains.md) | Design note (2026-11) | Substitution chains in type inference: why they made inference quadratic, the fix merged with #168 (bind the newer variable to the older), measurements on all four chain shapes, and union-find with path compression as the guarantee if a shape ever defeats it. |
| [`2026-11-vm-performance-review.md`](2026-11-vm-performance-review.md) | Dated review (2026-11) | Profiles of the cross-language suite: interpretive overhead, not GC, is the gap to Lua; ranked changes (release profile, constructor building, helper inlining, cached `ip`, allocation fixes) and where SIMD applies. |
| [`2026-12-curried-calls.md`](2026-12-curried-calls.md) | Measurement and change (2026-12) | Saturated curried calls cost about twice a tupled call because each missing argument allocated a closure; now one direct call, about 5× cheaper. Benchmark script and before/after results on both VMs. |
| [`2026-11-interpreter-research.md`](2026-11-interpreter-research.md) | Dated survey (2026-11) | Published interpreter and memory techniques mapped to Hiko: tail-call dispatch and stack caching, superinstructions and specialization, register VMs (wasmi, BEAM, Lua), verifier side tables, Perceus-style reuse, BOLT; with a suggested order. |
| [`shared-bytecode-decoder.md`](shared-bytecode-decoder.md) | Proposal, implemented under #306 | One bytecode decoder for tooling and VM load, with verification kept separate. |
| [`integer-ranges.md`](integer-ranges.md) | Approved phase 1 and research | Numeric design influences, fixed hierarchy and containment checks, three phases and implications for inference, runtime and APIs (#315 rev 2). |
| [`ipv4-representations.md`](ipv4-representations.md) | Measured experiment | ML and Erlang address syntax; compare tuple, constructor, record and opaque Int representations in two Hiko membership loops. |
| [`natural-positive.md`](natural-positive.md) | Earlier proposal | Builtin `Natural` and `Positive` types make negative counts, sizes and indices type errors: one Std rule, audit against #272, measured alternatives, open questions. |

## Import design

[Predictable imports without environment activation](import-scopes.md) — research only.
Sibling helpers, owner-relative project modules and declared dependencies;
Python, Rust and OCaml comparisons and a compatibility test plan.

## Recommended use

Open these only when exploring the specific experiment or mining design ideas. Verify implementation status in code before treating any R&D note as current behavior.
