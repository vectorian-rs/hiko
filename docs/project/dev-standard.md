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

Use the fewest files that give each responsibility a clear home. Start with `name.rs`.
When a part deserves its own name, declare `mod part;` there and put it in `name/part.rs`.
Use this layout for new and reorganized Rust modules across both workspaces. Do not add
`name/mod.rs`, `name/name.rs` or a directory just to hold one implementation file.
Cargo test helpers are an exception below.

- Keep `lib.rs` and `main.rs` focused on the public surface or startup. A small crate
  can fit in its root. A module owner can hold shared state and the operations that
  define it; it need not be an empty list of declarations.
- Name children for the decision they own: `fuel.rs`, `dispatch.rs`, `sandbox.rs`.
  The path supplies context: prefer `vm/fuel.rs` to `vm/vm_fuel.rs`. Avoid `misc`,
  `utils`, numbered parts and one file per type or method.
- Prefer siblings. Add another level only when a child has its own private family.
  If two files need constant cross-references or wider visibility just to work together,
  keep the invariant and its implementation together. At about 800 lines, look for a
  meaningful split. This is a review prompt, not a limit.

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

For a large private suite use `name/tests.rs` for shared setup and declarations,
then `name/tests/topic.rs` for distinct contracts. A test of just one child can
live under that child instead. Do not create both locations for the same contract.

For example, the VM can grow in stages. These are possible paths, not required files:

```text
src/
├── vm.rs                 # VM state, construction and entry points
└── vm/
    ├── dispatch.rs       # instruction execution
    ├── fuel.rs           # fuel leases and settlement
    ├── gc.rs             # collection and roots
    ├── host.rs           # host calls
    ├── register.rs       # register execution
    ├── runtime_bridge.rs # suspension and resumption
    ├── tests.rs          # shared private VM fixtures
    └── tests/
        ├── builtins.rs
        ├── fuel.rs
        └── sandbox.rs
```

Keep state in `vm.rs` until `machine.rs` would own a distinct invariant. Do not add
`execution.rs` as a second name for dispatch, or duplicate configuration limits in the VM.

#### Feature independence and test ownership

Treat minimal interpreter builds as first-class configurations. An optional capability
must build and run its own tests with only its real dependencies. Removing it must
not disable tests of unrelated behavior.

Put a test with the behavior it checks, not the representation it uses. For example,
the integer → string → integer round trip belongs to `builtin-convert`: both functions
are conversions. It must run with Convert alone. String splitting and joining must
remain testable with `builtin-string` alone.

- Gate only the part that needs an optional feature. If a test prints a result merely
  to observe it, check the value without Stdio too. Keep the enabled output assertion.
- Do not add a Cargo dependency, widen a grant or hide a misplaced test behind a
  second feature gate to make a profile pass.
- For affected features, check which tests actually run with no defaults, with the
  minimum required features, with each prerequisite omitted, and in default and
  all-feature builds. An unavailable import is not evidence of runtime denial:
  test denial with the capability compiled in but permission withheld.

#### Choosing boundaries by crate

Use these starting points when a change needs a split. They are not a migration checklist.

| Crate | Keep together or split by responsibility |
| --- | --- |
| `hiko-vm` | Start with `vm.rs` and the private suite above. Keep scheduler tests under `threaded`, not `vm`. Keep policy, heap, backend and shape tests with `config`, `heap`, `io_backend` and `shape_check` respectively. |
| `hiko-compile` | Keep compilation entry points and shared context in `compiler.rs`. Separate import processing, bytecode emission and pattern lowering under `compiler/` before splitting individual expressions. Keep loader resolution in `resolve.rs`. |
| `hiko-types` | Keep `InferCtx` and inference entry points in `infer.rs`. Group declarations in `infer/decl.rs` if needed; retain distinct unification, generalization and overload rules. |
| `hiko-syntax` | Keep lexer, parser, desugaring and formatting separate. Use the existing `parser/{decl,expr,pattern,types}.rs` boundaries for large parser test groups. |
| `hiko-cli` | Keep argument dispatch separate from commands. Keep installation, lock verification and policy distinct; share VM construction rather than repeating it per command. |
| `hiko-builtin-meta` | Keep one signature family per module and common ABI definitions together. Do not create a file per builtin. |
| `hiko-std-native` | Keep one module per native capability. Use `filesystem.rs` with `filesystem/{beneath,glob,walk}.rs` as the model for a larger family. |
| `hiko-common` | Keep shared HTTP, hash and timeout rules separate. Leave helpers used by only one crate in that crate. |
| `hiko-json` | Share the parsing core and errors; keep reader and owned-value behavior distinct. |
| `hiko-dict` | Keep the small dictionary implementation in `lib.rs` and verification in `verification.rs`. |
| `hiko-docgen` | Separate package input, export discovery, narrative, highlighting and page rendering. Do not split by output page. |
| `tree-sitter-hiko` | Keep the Rust binding small. Change generated parser files through their generator. |
| `hiko-distribution` | Keep CLI startup in `main.rs` and extension assembly in `bundle.rs`. |
| `hiko-ext-aws` | Keep registration in `lib.rs`. Separate shared profile handling and failure mapping before splitting S3, SQS or CloudWatch operations by service. |
| `hiko-ext-github` | Keep the adapter together until separate operations need their own policy or response handling. |
| `fixture`, `fixture-host` | Keep the extension and its host as separate small Cargo targets, not a shared production abstraction. |
| `hiko-syntax-fuzz`, `hiko-vm-fuzz` | Preserve Cargo's named fuzz targets and their entry files. Share setup only when inputs and invariants match. |

#### Moving existing modules

Make structural moves separately from behavior changes. For `vm/mod.rs` → `vm.rs`,
keep `mod vm;` and the child paths unchanged. Extracting inline `mod tests { … }` to
`vm/tests.rs` with `#[cfg(test)] mod tests;` preserves `vm::tests::…`. Adding another
module level changes test paths. Preserve existing names by default; for an approved
rename, map old to new names and update filters, ledgers and references together.
Compare test discovery and outcomes under the affected features, not just totals.
Preserve visibility, feature gates, assertions and public paths. When splitting a
subsystem, move its private tests by the same topics in the same change.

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
