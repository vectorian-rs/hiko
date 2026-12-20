# Development Standard

This document captures the working standards for changes in the Hiko repository. Prefer these rules unless a crate-level design or issue explicitly requires otherwise.

## General principles

- Preserve behavior unless the issue explicitly requests a behavior change.
- Prefer simple, explicit code over clever or overly compact code.
- Keep changes focused on the requested scope; avoid incidental rewrites.
- Make invariants visible with clear names, narrow types, and targeted tests.
- Avoid introducing new dependencies unless they remove meaningful complexity or are already part of the project architecture.
- Keep generated files in sync with their sources.

## Automation

Write repository tooling and ad hoc automation in TypeScript and execute it
with Bun. Install it with `mise install bun`; `mise.toml` pins the version used
by CI. The scripts use Bun and
Node standard-library APIs, with argument arrays passed to `Bun.spawn` for
subprocesses. Before `bun test scripts`, install the pinned WebAssembly grammar
for the [review map](agent-workflow.md#review-map) with
`bun install --cwd scripts/review-map --frozen-lockfile --ignore-scripts`.
Normal Cargo builds do not need this dependency.

The maintained entry points are `bun scripts/lint.ts`,
`bun scripts/bench.ts [output.md]`, and
`bun scripts/compare.ts [output.md] [benchmark ...]`.

## Rust style

- Run `cargo fmt` before committing. `bun scripts/lint.ts` runs the formatting and clippy checks that CI runs.
- Prefer small functions with descriptive names over large functions with hidden phases.
- Prefer explicit error propagation with `Result` over panics in production code.
- `unwrap`/`expect` are acceptable in tests and for truly infallible formatting into `String`; otherwise prefer contextual errors.
- Avoid unnecessary cloning and allocation, especially in compiler, formatter, and VM hot paths.
- Avoid broad visibility. Use private items by default; expose only stable crate APIs.
- Prefer concrete types and straightforward ownership over generic abstractions unless reuse is clear.
- Keep unsafe code out of normal changes unless unavoidable and documented with a safety comment.

## Error handling

- Return structured errors from library APIs where callers can recover or report diagnostics.
- CLI commands should print actionable errors and use stable exit codes.
- Preserve source locations/spans in diagnostics when available.
- Do not hide parse/type/runtime failures behind generic messages.

## Testing and verification

For tracked work, use the [issue cycle](delivery.md#default-issue-cycle).
Reproduce a bug with a failing regression check where practical, then fix it
and verify. In-scope test/CI/review failures repeat that loop under the same
approval; changes to the plan's scope or requirements return to planning.

For Rust changes, run the narrowest relevant set first, then broaden before committing:

```sh
cargo fmt
cargo check -p <crate>
cargo test -p <crate>
cargo clippy -p <crate> --all-targets -- -D warnings
```

For cross-crate or public behavior changes, prefer:

```sh
cargo check --workspace
cargo test --workspace
bun scripts/lint.ts
```

`bun scripts/lint.ts` runs `cargo fmt --all -- --check` and `cargo clippy
--workspace --all-targets -- -D warnings`, with default features,
`--all-features`, and `--no-default-features`. CI (`.github/workflows/lint.yml`) runs it on every pull
request and on pushes to `main`. It uses Rust 1.99.1; set `RUST_TOOLCHAIN` to
check with another toolchain.

If `cargo` resolves to a mise shim, plain `cargo fmt` fails with "shim
fallback recursion detected for cargo-fmt". Pass the toolchain explicitly
(`cargo +1.99.1 fmt`, as `bun scripts/lint.ts` does) or put `~/.cargo/bin` first
on `PATH`.

Add or update tests for:

- bug fixes
- public API behavior
- parser/formatter round trips
- compiler/typechecker/runtime boundary behavior
- regression-prone ABI or encoding assumptions

### Test placement and module layout

Choose the test location by what the test needs to see, not by whether it is
fast or slow. Follow the [Rust testing model][rust-testing] and
[Cargo's test target layout][cargo-test-targets]:

| Test | Put it here |
| --- | --- |
| A focused check of a private helper or invariant | A short `#[cfg(test)] mod tests { ... }` beside the implementation. |
| A growing suite that needs private access | `#[cfg(test)] mod tests;` in the owning module, with the body in its child file (for example, `src/sendable/tests.rs` for `src/sendable.rs`). Keep existing named test modules when that makes their scope clearer. |
| A public API, CLI, or cross-component contract | The owning crate's `tests/`, grouped by subsystem or contract. Use public entry points; do not make internals public for a test. |
| A runnable Hiko behavior fixture | `tests/run/`, driven by an existing Rust harness. Keep crate-specific fixtures beside their harness. |
| A public usage example | A doctest when it can run cheaply and deterministically; use integration tests for broader environment or policy setup. |

Keep private shared test support behind `#[cfg(test)]`. Integration tests
compile the library as a dependency and cannot use its test-only modules;
put shared integration helpers in `tests/common/mod.rs`, not `tests/common.rs`
(which Cargo discovers as another test binary). Use `[dev-dependencies]` for
test-only dependencies. Keep benchmarks and fuzz harnesses separate from the
ordinary test suite. Reuse an existing fixture helper when its setup and
capability grants match; avoid a workspace-wide test utility crate by default.

Organize modules around responsibilities and invariants. Can a contributor
find the implementation and its tests from the task name, and usually make the
change without editing the parent module? Around 800 lines is a prompt to look
for a real boundary, not a limit. Keep a protocol and its invariants together
when splitting them would make review harder.

When splitting a subsystem by responsibility, group its private tests by the
same topics in the same change. Keep the relocation mechanical: preserve test
function names, feature gates, and assertions, and check any test filters that
refer to the old module paths.

[rust-testing]: https://doc.rust-lang.org/book/ch11-03-test-organization.html
[cargo-test-targets]: https://doc.rust-lang.org/cargo/reference/cargo-targets.html#tests

### Concurrent runtime fixtures

Use a deterministic blocking backend or an explicit handshake when a test
requires a child to remain blocked until cancellation: `hiko-vm`'s lifecycle
tests share `StuckIoBackend`, which never completes a request and records
cancellations. `MockIoBackend` completes sleep requests immediately,
regardless of the requested duration; a long mock sleep is not a scheduling
barrier.

When checking a threaded root's output, first assert or report
`runtime.failure(pid)`. `run_to_completion()` returning `Ok` does not by
itself establish that the root process succeeded.

## Parser and formatter standards

- Keep the handwritten parser/typechecker pipeline separate from source-preserving formatting concerns.
- Tree-sitter grammar changes must update generated artifacts:
  - `crates/tree-sitter-hiko/src/grammar.json`
  - `crates/tree-sitter-hiko/src/node-types.json`
  - `crates/tree-sitter-hiko/src/parser.c`
- Install the locked Tree-sitter CLI with Bun. From the repository root:

```sh
bun install --cwd crates/tree-sitter-hiko --frozen-lockfile
bun scripts/test-syntax.ts
```

The syntax job runs this same check: regenerate in a temporary directory,
compare the parser, JSON files and C headers, then run the corpus and Rust
syntax/editor tests. In a Git checkout it also checks every tracked `.hml`
source and its in-memory formatter output with both parsers, preserving
comments, normalized AST and formatter fixed point. List negative fixtures
by path and exact compiler diagnostic in `crates/tree-sitter-hiko/tests/tracked.rs`;
both parsers must reject them. An empty inventory fails.

To intentionally update generated files, run
`npm run generate` in `crates/tree-sitter-hiko` and rerun the check.

- `hiko fmt` must be deterministic and idempotent.
- Formatter output should remain parseable by `tree-sitter-hiko`; for valid Hiko source, it should also remain compatible with the compiler parser unless explicitly documented.
- Preserve comments intentionally, not as an afterthought.

## Builtin and module naming

- Name public modules after semantic nouns; conversions belong to their owning
  module as `of_x` / `to_x`, not a catch-all conversion module.
- Keep the [builtin audit](../builtins/builtin-audit.md) in sync with metadata,
  including disabled optional families and runtime-only aliases. The audit is
  checked mapping data, never a second runtime registry.
- Prefer thin wrappers over new primitives. A primitive needs irreducible host,
  runtime or representation behavior, or measured justification for composition.
- Availability is not permission. New thin conversion/System wrappers defer
  non-strict lookup until invocation; `--strict` checks all imported bodies.
  Never grant unused peer capabilities implicitly or change existing raw APIs
  as a side effect of adding a module. Proposed future keys are not active keys.

## Compiler and typechecker standards

- Keep source-of-truth metadata centralized where possible.
- Avoid duplicated builtin/type/runtime ABI tables.
- When constructor tags or runtime encodings matter, add regression tests for ABI stability.
- Prefer clear diagnostic messages that mention the user-visible construct involved.

## VM and runtime standards

- Treat runtime encodings, builtin names, constructor tags, and process/error values as ABI-sensitive.
- Avoid unnecessary cloning in value delivery, builtin calls, and runtime scheduling paths.
- Keep concurrency behavior explicit and testable.
- For process/runtime behavior, add tests for cancellation, failure, reaping, fuel/limit handling, and sendability boundaries where relevant.

## CLI standards

- Keep command behavior predictable and script-friendly.
- Support `--check`-style CI workflows where appropriate.
- Use nonzero exit codes consistently:
  - `0`: success
  - `1`: requested check failed, such as formatting needed
  - `2` or another documented nonzero code: parse/usage/tooling error, where already established
- Do not mutate files in `--check` mode.

## Documentation standards

- Document user-facing commands, config, policies, and language behavior close to the feature.
- Keep examples executable or syntactically valid where possible.
- Update issue comments with implementation commit and validation commands when closing tracked work.

## Git and issue workflow

- Use one branch/PR per implementation issue, reusing an existing PR when present.
- Keep an [issue checkpoint](delivery.md#verification-checkpoint) with the plan
  revision/approval, phase/owner, PR head, acceptance evidence, findings, and
  next action. Evidence names the exact head; refresh affected checks after edits.
- Keep unrelated local changes untouched.
- Mention unrelated dirty files before committing if they exist.
- Use focused commit messages that describe the behavior or architecture change.
- For GitHub issues, comment with:
  - implementation commit
  - short summary
  - validation commands
- For delivery work, present the ready PR to the maintainer, confirm its merge,
  then close the completed issue and update the roadmap/project state. Refresh
  `main` before starting dependent work. Trackers close only when their own
  completion criteria are met.
