# Development standard

Use these rules unless the issue or crate design explicitly requires an exception.

## General principles

- Change only what the issue requires. Preserve behavior unless the issue specifies a change.
- Use clear names, narrow types and focused tests to show what must stay true.
- Prefer simple, explicit code. Add a dependency only if the architecture requires it or it removes substantial complexity.
- Regenerate affected files when their sources change.

## Automation

Write tools and one-off scripts in TypeScript. Run them with Bun.
Install the CI version from `mise.toml` with `mise install bun`.
Use Bun and Node standard APIs. Pass argument arrays to `Bun.spawn`.

Before `bun test scripts`, install the pinned WebAssembly grammar for the
[review map](agent-workflow.md#review-map):

```sh
bun install --cwd scripts/review-map --frozen-lockfile --ignore-scripts
```

Cargo builds do not need this dependency. Use these commands for routine checks and measurements:

- `bun scripts/lint.ts`
- `bun scripts/bench.ts [output.md]`
- `bun scripts/compare.ts [output.md] [benchmark ...]`

## Rust style

- Give each function a clear purpose and name.
- Keep items private by default. Expose only stable crate APIs.
- Prefer concrete types and simple ownership until you have a clear use for an abstraction.
- Avoid unnecessary copies and allocations, especially in the compiler, formatter and VM.
- Avoid unsafe code. If you cannot avoid it, explain why the operation is safe in a safety comment.

## Error handling

- Prefer `Result` to a panic. Return structured library errors when callers can recover or report a diagnostic.
- Reserve `unwrap` and `expect` for tests and infallible formatting into `String`. Otherwise give the error context.
- Name the construct the user wrote. Preserve available source spans and the specific parse, type or runtime failure.
- Tell CLI users how to fix the problem. Keep exit codes stable.

## Testing and verification

For tracked work, follow the [issue cycle](delivery.md#default-issue-cycle).
When possible, reproduce a bug with a failing regression test before fixing it.
Repeat the fix and check for in-scope test, CI or review failures under the same approval.
Return to planning if scope or requirements change.

Before committing Rust changes, start with the affected crate:

```sh
cargo fmt
cargo check -p <crate>
cargo test -p <crate>
cargo clippy -p <crate> --all-targets -- -D warnings
```

For changes across crates or to public behavior, also run:

```sh
cargo check --workspace
cargo test --workspace
bun scripts/lint.ts
```

CI runs the lint script on every PR and push to `main` (`.github/workflows/lint.yml`).
It checks `cargo fmt --all -- --check` and runs `cargo clippy --workspace --all-targets -- -D warnings`
with default features, `--all-features` and `--no-default-features`.
Set `RUST_TOOLCHAIN` to override Rust 1.99.1.

If mise reports “shim fallback recursion detected for cargo-fmt”, run `cargo +1.99.1 fmt`.
Alternatively, put `~/.cargo/bin` first on `PATH`.

Test bug fixes, public APIs, parser and formatter round trips, compiler and runtime
boundaries, and ABI or encoding assumptions that could regress.

### Test placement and module layout

Choose the location by the access a test needs, not its speed.
Follow [Rust test organization][rust-testing] and [Cargo test targets][cargo-test-targets].

| What must the test access? | Where to put it |
| --- | --- |
| One private helper or invariant | A short `#[cfg(test)] mod tests { ... }` beside the code. |
| Several private items | Declare `#[cfg(test)] mod tests;` in the owner. For `src/sendable.rs` use `src/sendable/tests.rs`. Keep descriptive module names. |
| A public API, CLI or cross-component contract | Group tests by contract in the crate’s `tests/`. Do not expose private items for tests. |
| A runnable Hiko fixture | Use the existing Rust harness for `tests/run/`. Keep crate-specific fixtures beside their harness. |
| A public example | Use a doctest for cheap, deterministic examples. Use integration tests for environment or policy setup. |

Guard private test helpers with `#[cfg(test)]`. Integration tests compile the library
as a dependency and cannot see those helpers. Share integration helpers in
`tests/common/mod.rs`. Cargo treats `tests/common.rs` as a separate test binary.

Use `[dev-dependencies]` for test dependencies. Keep benchmarks and fuzz harnesses separate.
Reuse fixture helpers when setup and grants match. Avoid a workspace-wide test crate by default.

Group code by responsibility so contributors can find and change it without editing the parent module.
At about 800 lines, look for a meaningful split. This is not a limit.
Keep a protocol with its invariants if splitting them makes review harder.

When splitting a subsystem, move its private tests by the same topics in the same change.
Preserve test names, feature gates and assertions. Check filters that use old module paths.

[rust-testing]: https://doc.rust-lang.org/book/ch11-03-test-organization.html
[cargo-test-targets]: https://doc.rust-lang.org/cargo/reference/cargo-targets.html#tests

### Concurrent runtime fixtures

To keep a child blocked until cancellation, use a handshake or a deterministic blocking backend.
In `hiko-vm`, `StuckIoBackend` records cancellations and never completes requests.
Do not use a long sleep as a barrier. `MockIoBackend` completes sleeps immediately.

Check or report `runtime.failure(pid)` before checking a threaded root’s output.
An `Ok` from `run_to_completion()` does not prove that the root succeeded.

## Parser and formatter standards

Keep source formatting separate from the handwritten parser and typechecker.
Preserve comments. Make `hiko fmt` deterministic and idempotent.
Keep output parseable by `tree-sitter-hiko`. For valid input, preserve compiler
parser compatibility unless you document an exception.

After a grammar change, update `grammar.json`, `node-types.json` and `parser.c`
in `crates/tree-sitter-hiko/src/`. Install the locked CLI from the repository root:

```sh
bun install --cwd crates/tree-sitter-hiko --frozen-lockfile
```

Run `npm run generate` in `crates/tree-sitter-hiko` to update generated files.
Return to the root and run `bun scripts/test-syntax.ts`.

The syntax job regenerates files in a temporary directory. It compares the parser,
JSON files and C headers, then runs the corpus and Rust syntax and editor tests.
In Git, it checks tracked `.hml` files and formatted output with both parsers.
Comments and normalized ASTs must survive. A second format must change nothing.
An empty inventory fails. List negative fixtures by path and exact compiler diagnostic
in `crates/tree-sitter-hiko/tests/tracked.rs`. Both parsers must reject them.

## Builtin and module naming

- Name public modules for the concepts they own. Put `of_x` and `to_x` conversions in the owning module.
- Update the [builtin audit](../builtins/builtin-audit.md) from metadata, including disabled families and runtime aliases. It is not a registry.
- Prefer thin wrappers. Justify a primitive with required host, runtime or representation behavior, or measurements of composition.
- Separate availability from permission. New thin conversion and System wrappers defer non-strict lookup until invocation. `--strict` checks all imported bodies.
- Never grant unused peer capabilities implicitly. Do not change raw APIs when adding modules. Proposed keys are inactive.

## Compiler and typechecker standards

Keep one source for builtin, type and runtime ABI metadata where possible.
Test constructor tags and encodings for compatibility when they affect the ABI.

## VM and runtime standards

Treat encodings, builtin names, constructor tags and process and error values as ABI-sensitive.
Avoid unnecessary clones during delivery, builtin calls and scheduling.
Make concurrency explicit. Test relevant cancellation, failure, reaping, fuel, limits and sendability boundaries.

## CLI standards

Keep commands predictable for scripts. Support `--check` for CI where appropriate.
Never modify files in check mode. Preserve established exit codes:

- `0`: success.
- `1`: a requested check failed, for example because a file needs formatting.
- `2` or another documented nonzero code: parse, usage or tooling error.

## Documentation standards

Document commands, configuration, policy and language behavior with the feature.
Use runnable examples where possible. Otherwise check the syntax.

## Git and issue workflow

- Use one branch and PR per implementation issue. Reuse an existing PR.
- Leave unrelated edits untouched. Report them before committing.
- Describe the behavior or architecture change in each commit message.
- Record the approved revision, phase, owner, PR head, evidence, findings and next action in the [issue checkpoint](delivery.md#verification-checkpoint).
- Name the exact head. Repeat affected checks after edits.
- Before closing the issue, comment with the implementation commit, summary and validation commands.
- Present the ready PR to the maintainer. Confirm the merge before closing the issue. Update the roadmap and project state.
- Refresh `main` before dependent work. Close trackers only when they meet their own completion criteria.
