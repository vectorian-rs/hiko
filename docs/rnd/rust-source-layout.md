# Rust source layout: merged changes and remaining proposals

This note compares the plan after [#334](https://github.com/vectorian-rs/hiko/pull/334)
with [main at db116d9](https://github.com/vectorian-rs/hiko/tree/db116d9ea3fa78b2cceac20090a60333dbe784df).
See the [system map](../architecture/system.md) for the architecture and
[tracker #339](https://github.com/vectorian-rs/hiko/issues/339) for progress and
separate implementation plans. The sequence below is historical. Extension handling and
source resolution now have [separate files](../../crates/hiko-compile/src/compiler/).
See [compiler metadata](1.0-research.md#compiler-metadata) for the remaining overlap.

**Merged** describes the baseline. **Proposed** paths are candidates, not a
migration checklist. **Retain** means no split is recommended. Keep the two
workspaces and two standalone fuzz packages. No new crate is needed.

Trees are relative to each package. Braces list sibling files. Unlisted files
stay put. Keep public paths, feature gates and test targets; use private children,
not new public APIs.

## Root workspace · crates/

### hiko-cli — merged: command handling and artifact generation

```text
src/
  main.rs                       standalone host, no providers
  lib.rs                        run, command dispatch, public exports
  {args,diagnostics,policy}.rs  flags, source diagnostics, manifest selection
  {run,check,fmt}.rs            command bodies
  {compile,strict}.rs           shared compilation and strict surface checks
  {host,modules,inspect}.rs     provider registration, inventory, inspection
  {install,lock_verify}.rs      package operations
  build_vm.rs                   artifact generation sequence
  build_vm/{seal,providers,cargo,tests}.rs  sealed inputs, pins, manifest, tests
```

[#343](https://github.com/vectorian-rs/hiko/pull/343) left dispatch in `lib.rs`
and moved flag parsing, policy selection and strict checks into separate modules.
`inspect_program_work` now lives in `inspect.rs`.
[#345](https://github.com/vectorian-rs/hiko/pull/345) separated generated provider
pin checks from host registration. Sealed entry diagnostics in `build_vm/seal.rs`
use the compiler’s `source_location` for line and column.

### hiko-compile — merged loader split; proposed compiler boundaries

**Merged** in [#357](https://github.com/vectorian-rs/hiko/pull/357):

```text
src/
  package.rs                    package identity, dependency checks, catalog
  compiler.rs                   Compiler, compile_with_ctx, pass order
  compiler/manifest.rs          project paths, manifest and lock validation
  compiler/cache.rs             cache paths and verified writes
  compiler/tests.rs             shared private tests
  {captures,chunk,op,decode,disasm}.rs
```

**Proposed** children of `src/compiler/`, in separate reviews:

```text
extensions.rs                   extension validation, dependencies, native ownership
imports.rs                      source resolution, interfaces, import reuse
{bindings,functions}.rs         locals and upvalues, closure construction
{expr,patterns,emit}.rs         tail positions, match branches, byte encoding
```

Start with [#358](https://github.com/vectorian-rs/hiko/issues/358). Cache reads
and import resolution still live in `compiler.rs`. Preserve the existing resolver
and keep pass order visible: inference must finish before emission. Split
`tests.rs` by topic only if shared fixtures can stay private.

### hiko-vm — proposed: review each subtree separately

```text
src/
  config.rs                     RunConfig and construction order
  config/{limits,capabilities,providers,emit,tests}.rs
  builder.rs                    VM assembly
  extension.rs                  provider exports and linked declarations
  extension/{admission,job}.rs  native budgets, job and slot lifetime
  shape_check.rs                shared shape rules
  shape_check/{parse,value,sendable,tests}.rs
  vm/mod.rs                     VM state and entry points
  vm/{load,frames,tests}.rs     loading, frame types, inline tests
  vm/{dispatch,register,gc,host,runtime_bridge}.rs
  io_backend.rs                 backend contract, requests and results
  io_backend/{upload,pool,timers,http,mock}.rs
  {heap,budget,sendable,verify}.rs
  {runtime,runtime_ops,scheduler,threaded}.rs
```

`config.rs` both applies policy and emits Rust. `shape_check.rs` parses
signatures and checks two value representations. Start with those splits.
Keep policy application and Rust source generation tied to the same capability
definitions. Both generated hosts and `config/emit.rs` should continue to use
`ProviderExport::builtin_registrations` rather than rebuilding signatures.

Keep `Extension::validate_additions` in `extension.rs`: the builder can reuse
checked declarations, but capacity and namespace checks must still cover the
whole registry. Preserve `tests/extension/admission.rs`. Leave verification
in `verify.rs` and the choice of checked load path in `vm/load.rs`. Do not
move scheduling into dispatch or merge the two runtimes.

Move upload reservation, dispatch and settlement together. Keep the native
job's slot with its cancellation and completion logic. Defer these moves if
they require changing drop order, synchronization or ownership.

### hiko-syntax — merged: grammar and lowering rules

```text
src/
  parser.rs                     Parser, token cursor, nesting and entry point
  parser/{decl,expr,pattern,types,tests}.rs
  desugar.rs                    program and expression lowering
  desugar/{scope,rename,signature}.rs
  {ast,lexer,token,span,intern,constfold,format,pretty}.rs
```

[#347](https://github.com/vectorian-rs/hiko/pull/347) grouped grammar rules on
one `Parser`. [#349](https://github.com/vectorian-rs/hiko/pull/349) separated
structure scope, renaming and signature assertions. Comment preservation stays
in `format.rs`.

### hiko-types — merged: one inference context

```text
src/
  infer.rs                      InferCtx and declaration inference
  infer/{unify,generalize,overload,expr,pattern,annotation}.rs
  infer/interface.rs            existing module interface boundary
  infer/tests.rs                private inference tests
  {ty,exhaustive}.rs
```

[#352](https://github.com/vectorian-rs/hiko/pull/352) grouped unification and
generalization; [#355](https://github.com/vectorian-rs/hiko/pull/355) grouped
expression, pattern, annotation and overload rules. These are methods on the
same `InferCtx`, not separate owners of levels or work budgets. A test split by
topic remains optional.

### hiko-builtin-meta — retain one registry

```text
src/
  lib.rs                        public metadata and registry iteration
  {abi,native_type,signatures,internal}.rs
  {convert,filesystem,http,json_reader,...}.rs
  audit_tests.rs
```

Keep the domain tables flat. A second hierarchy mirroring VM implementations
would obscure which crate owns names, capability paths and constructor tags.

### hiko-std-native — proposed: isolate filesystem mechanisms

```text
src/
  filesystem.rs                 public operations and error classification
  filesystem/{beneath,glob,walk}.rs
  {io,http,exec,date,json,regex}.rs
```

Move the platform-specific `beneath` module intact. Keep rooted and ambient
variants beside each other within each traversal. Grants stay with the VM.

### hiko-common and hiko-json — retain both layouts

```text
hiko-common/src/{lib,hash,http,timeouts}.rs
hiko-json/src/{lib,core,reader,owned,error}.rs
```

**hiko-common** keeps transport, timeouts and hashing independent of VM policy.
**hiko-json** keeps one cursor implementation behind borrowed and owned readers.
Do not combine it with the native JSON DOM decoder.

### hiko-docgen — merged: reading and rendering

```text
src/
  main.rs                       arguments and generation order
  {package,exports,highlight}.rs  discovery, syntax-tree exports, code spans
  {pages,narrative}.rs          generated indexes and source pages vs HTML patches
```

[#341](https://github.com/vectorian-rs/hiko/pull/341) separated package validation,
syntax analysis and rendering. Both output paths share the highlighter.

### tree-sitter-hiko — retain the generator layout

```text
grammar.js   queries/   test/corpus/   build.rs
src/{lib.rs,parser.c,grammar.json,node-types.json}
```

Keep generated artifacts at their tool-defined paths. Rust bindings and
parser parity tests stay in `src/lib.rs`.

## Provider workspace · extensions/

### hiko-distribution — retain the composition root

```text
build.rs                       pin provider sources and bundle locked Std for AWS
src/main.rs                    register providers and choose host limits
src/bundle.rs                  catalog shared by build and binary
tests/{distribution.rs,common/mod.rs}
```

Keep provider feature selection here, not in the standalone CLI.

### hiko-ext-aws — proposed: split authentication from services

```text
src/
  lib.rs                       AWS export, builtin table and embedded modules
  {policy,client}.rs           configuration and SDK client setup
  sso.rs                       profile selection and credential flow
  sso/{profile,token}.rs       settings and cached token handling
  {s3,sqs,cloudwatch}.rs       service calls and service-specific results
  {Config,S3,SQS,CloudWatch}.hml
tests/policy.rs
```

Extract from `lib.rs`. Keep authorization before client use and alarm row
conversion with CloudWatch, not credential handling.

### hiko-ext-github — proposed: separate issue operations from the gh process

```text
src/
  lib.rs                       provider export and embedded Issue.hml
  policy.rs                    configuration and repository checks
  issue.rs                     create, view, list and ordered update steps
  gh.rs                        subprocess and exit/output handling
  Issue.hml
tests/policy.rs
```

Extract from `lib.rs`. Keep multi-step update ordering outside the process helper.
For both providers, moving source files changes `provider_source_hash` because it
hashes names as well as contents. Rebuild the distribution and verify pin checks.

### fixture and fixture-host — retain separate test packages

```text
fixture/src/lib.rs             valid and intentionally invalid provider exports
fixture-host/build.rs          fixture source pin
fixture-host/src/main.rs       registration scenarios
fixture-host/tests/driver.rs   end-to-end host checks
```

Keep the producer and consumer separate so the driver tests a real crate boundary.

## Standalone fuzz packages — retain targets; proposed VM codec split

```text
crates/hiko-syntax/fuzz/       hiko-syntax-fuzz
  fuzz_targets/{fuzz_lexer,fuzz_parser,fuzz_roundtrip}.rs
crates/hiko-vm/fuzz/           hiko-vm-fuzz
  src/lib.rs                   bounded execution and public fuzz helpers
  src/codec.rs                 extract corpus encoding and decoding from lib.rs
  src/bin/seed_corpus.rs
  fuzz_targets/                retain all existing targets and names
```

Keep syntax targets independent. In VM fuzzing preserve corpus bytes and
helper exports; the corpus codec is not the production bytecode decoder.

## Review order

After the compiler work, assess native filesystem traversal, then the AWS and
GitHub providers with their host fixtures. For the VM, review configuration and
shape validation first. Defer dispatch, budgets and cancellation-sensitive moves
unless a concrete maintenance problem justifies them. Assess the fuzz codec
separately.

For each move, compare test inventories, update path-sensitive tooling and
check relative includes, macro paths and public re-exports. Keep private tests
near their owner and public tests under `tests/`. Preserve benchmark, fuzz and
formal model entry points. Reject a split that requires wider public visibility.

- Start with `cargo test --locked -p <package>` in the owning workspace. For
  root changes run `bun scripts/lint.ts` and `cargo test --workspace --locked`
  with and without `--all-features`. Compare diagnostics, spans and disassembly
  for frontend changes; check fuel, cancellation and parity for VM changes.
- In `extensions/`, follow the [provider test workflow](../../.github/workflows/test.yml),
  including offline builds and ignored driver and distribution tests. Confirm
  a stale pin is rejected. Do not contact live services.
- Check each fuzz manifest separately and replay existing seeds before and
  after any codec move. These are future implementation checks, not results.
