# Rust source layout after #334

**Proposal only.** The baseline is [ecc82e8](https://github.com/vectorian-rs/hiko/tree/ecc82e8e8a12dd81486edde1b0393bb08ac6f2bf),
where [#334](https://github.com/vectorian-rs/hiko/pull/334) merged. See the
[system map](../architecture/system.md) for the implemented architecture.

Keep the two workspaces and two standalone fuzz packages. The most useful
splits are inside the CLI, compiler and VM. None requires a new crate.
These are navigation problems, not known correctness defects. The smaller
extractions below are optional, not prerequisites for the larger ones.

Trees are relative to each package. Braces list sibling files. A parent such
as `parser.rs` keeps its entry points; the files under `parser/` take the named
responsibilities from that parent. Unlisted files stay put. Keep public paths,
feature gates and test targets; use private children, not new public APIs.

## Root workspace · crates/

### hiko-cli — split command handling from policy resolution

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

Today `lib.rs` parses flags, resolves policy and scans bytecode for strict
violations. Move those helpers to `args`, `policy` and `strict` respectively.
Move `inspect_program_work` to the existing `inspect.rs`. Keep provider
registration in `host.rs`; checking a source pin for a generated executable
belongs in `build_vm/providers.rs`. Keep sealed entry diagnostics in
`build_vm/seal.rs`, using the compiler’s `source_location` for line and column.

### hiko-compile — separate loading, inference and emission

```text
src/
  package.rs                    package identity, dependency checks, catalog
  compiler.rs                   Compiler, compile_with_ctx, pass order
  compiler/{manifest,cache,extensions}.rs
  compiler/imports.rs           source resolution, interfaces, import reuse
  compiler/{bindings,functions}.rs  locals and upvalues, closure construction
  compiler/{expr,patterns,emit}.rs  tail positions, match branches, byte encoding
  compiler/tests.rs             shared private fixtures
  compiler/tests/{imports,closures,patterns}.rs
  {captures,chunk,op,decode,disasm}.rs
```

Move lock validation, verified cache I/O and extension binding out of
`compiler.rs`. Keep the two passes visible together: inference must finish
before emission. Imports use the existing catalog, not a second resolver.

### hiko-vm — review each subtree separately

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

### hiko-syntax — group grammar and lowering rules

```text
src/
  parser.rs                     Parser, token cursor, nesting and entry point
  parser/{decl,expr,pattern,types,tests}.rs
  desugar.rs                    program and expression lowering
  desugar/{scope,rename,signature}.rs
  {ast,lexer,token,span,intern,constfold,format,pretty}.rs
```

Keep precedence and chain checks together. Separate structure renaming from
signature assertions. Keep comment preservation in `format.rs`, not the parser.

### hiko-types — keep one inference context

```text
src/
  infer.rs                      InferCtx and declaration inference
  infer/{unify,generalize,overload,expr,pattern,annotation}.rs
  infer/interface.rs            existing module interface boundary
  infer/tests.rs                shared private fixtures
  infer/tests/{generalization,records,overloads}.rs
  {ty,exhaustive}.rs
```

Split methods, not state. Preserve level changes, work charges and diagnostic
spans. Pattern typing and exhaustiveness checking remain distinct.

### hiko-builtin-meta — keep one registry

```text
src/
  lib.rs                        public metadata and registry iteration
  {abi,native_type,signatures,internal}.rs
  {convert,filesystem,http,json_reader,...}.rs
  audit_tests.rs
```

Keep the domain tables flat. A second hierarchy mirroring VM implementations
would obscure which crate owns names, capability paths and constructor tags.

### hiko-std-native — isolate filesystem mechanisms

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

### hiko-docgen — separate reading from rendering

```text
src/
  main.rs                       arguments and generation order
  {package,exports,highlight}.rs  discovery, syntax-tree exports, code spans
  {pages,narrative}.rs          generated indexes and source pages vs HTML patches
```

Extract from `main.rs`. Keep one highlighter for both output paths. Compare
regenerated pages byte for byte.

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

### hiko-ext-aws — split authentication from services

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

### hiko-ext-github — separate issue operations from the gh process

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

## Standalone fuzz packages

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

Start with docgen or CLI command extraction. Review parser, inference and
compiler changes one crate at a time. Review provider moves with the host
fixtures. Leave VM dispatch, budgets and cancellation-sensitive changes last.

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
