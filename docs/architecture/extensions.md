# Extensions

An extension adds builtins, opaque types and Hiko modules from outside the
core crates. The GitHub and AWS integrations are extensions
(`extensions/hiko-ext-github`, `extensions/hiko-ext-aws`); the core has no
code for either.

## What an extension is

`hiko_vm::extension::Extension` is a static description:

```rust
pub static GITHUB: Extension = Extension {
    name: "github",                      // [extensions.github] in a run config
    types: &[],                          // opaque types, such as "aws_config"
    builtins: &[ /* ExtensionBuiltin */ ],
    modules: &[("Github.Issue", include_str!("Issue.hml"))],
    requires: &["Std.Result", "Std.List", "Std.Option"],
    configure,                           // fn(&toml::Value) -> Result<ExtensionState, String>
};
```

For module names and `requires`, start each dotted segment with an uppercase
ASCII letter and use only ASCII letters, digits and underscores.
Core builtin names are reserved even when
the driver disables their Cargo feature: generated hosts use `builtin-all`.

Each `ExtensionBuiltin` has a name, a host type signature in the same dialect
as the core Rust builtin signatures, and a function:

- `ExtensionFn::Sync(fn(&[Value], &mut Heap) -> Result<Value, String>)` runs
  on the VM thread, like a core builtin.
- `ExtensionFn::Async(fn(&[Value], &mut Heap) -> Result<AsyncJob, String>)`
  checks its arguments and policy on the VM thread and returns a job. Under
  the threaded runtime the job runs on the I/O pool and the process
  suspends, like `http_get`; otherwise it runs inline. The job gets no heap
  and takes a `&JobContext` for cancellation, deadlines and shared budgets.
  It returns a `SendableValue` or a terminal failure.

Result type variables must come from argument data. Extensions can read
values directly or inside tuples, lists, options and await results. They
cannot invoke Hiko callbacks or await processes. The compiler therefore
rejects `string -> 'a`, `(unit -> 'a) -> 'a` and `'a pid -> 'a`.

An extension can forward a process handle with its exact type, as in
`'a pid -> 'a pid` or `'a pid list -> 'a pid list`. Forwarding supplies
only the handle: neither `'a pid -> 'a pid * 'a` nor `'a pid -> 'b pid`
is valid.

### Compiler-visible native ownership

`Extension::compile_surface` retains each native builtin and opaque type's
extension owner in `ExtensionSurface::provenance`. A synthetic extension module
gets only that proven owner's raw basis, plus its explicit imports. Ordinary
library and project modules do not inherit the entry's linked native surface,
and an imported extension module does not re-export its raw basis.

Opaque types keep their Rust signature keys and handle kinds. Hiko source
uses the PascalCase spelling (for example, `host_handle` becomes `HostHandle`).
Choose keys whose source spellings are distinct in the configured native
basis: `foo_bar` and `fooBar` both produce `FooBar`, so they cannot coexist
there.

Rust embedders constructing `ExtensionSurface` directly must supply
`ExtensionProvenance` for native members used by their synthetic modules;
incomplete or ambiguous ownership fails closed. The entry still has its
configured host basis. Ownership never grants a runtime capability: the
existing extension policy and current-process limits still apply.

Only core native signatures may mention the integer domains `natural` and
`positive`. Extension declarations (sync or async) cannot use them, even inside
containers or callbacks. As with other types, a polymorphic Rust implementation
must forward values according to its declared signature; the runtime cannot
recover an erased type variable.

## Turning one on

The core workspace builds without `extensions/`, even with all features.
Build the reference distribution instead of enabling provider features on
`hiko-cli`. Copy the resulting `extensions/target/release/hiko` executable;
there are no plugins to install or discover.

```sh
cargo build --release --locked --manifest-path extensions/Cargo.toml --features ext-github,ext-aws
```

A Rust host calls `hiko_cli::run` with its static provider catalog, bundled
packages and [host authority](#native-host-authority). Each provider pairs
its extension with a Cargo package, source, Rust export for generated crates
and a pure policy validator. These are host inputs, not policy keys. For example:

```rust
// In the provider library root:
hiko_vm::export_provider!(FIXTURE_EXPORT, FIXTURE, validate_config, ["default", "signal"]);
// In the host catalog:
hiko_cli::Provider::new(&fixture_signal::FIXTURE_EXPORT, "extensions/fixture", env!("FIXTURE_SOURCE"))
```

Declare the export once at the library root, not in a submodule. Its Rust crate name (here `fixture_signal`)
can differ from its package name (`fixture`) via `[lib] name`. List every provider Cargo feature,
including `"default"` if declared, implicit optional-dependency features and
features that are not enabled. List each feature once; use `[]` for none.
Registration rejects duplicates. Generation checks completeness against the pinned manifest.
The extension name is a policy key (for example, `fixture-signal`), not a Hiko
identifier. Builtins and types must be identifiers, not Hiko keywords. Builtin
names cannot start with an uppercase letter: those are constructors.
Generation disables implicit defaults and enables the features compiled into
the provider. Before calling providers, generated startup compares the linked
features, name, types, builtin signatures and dispatch modes, module sources
and requirements with the generating host’s declarations. A different target
or profile can change these even with the same source pin. Register the original static, not a copy.
The host and provider are trusted Rust: hand-forged declarations, dependencies
and build flags are not authenticated.

Use `hiko modules` for the sorted compiled list, or
`hiko modules --config hiko.toml --policy sre-cloudwatch --json` for the
policy selection. Without `--policy`, the manifest default applies. JSON has
`scope` (`compiled` or `enabled`) and `modules` (`name`, `provider`). Visibility
neither verifies imports nor grants a service operation. Filtered inventory,
`check`, `disasm` and `build-vm` check host trust, then validate tables without calling
`configure` or initializing clients. `run` validates all selected tables before
compilation. Only after compilation and any strict checks succeed does it call
`configure` once per selected provider. A trusted provider must share the same policy parser with `configure`
and keep validation free of output and service calls.

A run config turns a linked extension on with a table. Selection rejects
non-table entries before any provider callback. `configure` turns the table
into the extension's state:

```toml
[extensions.github]
list = ["vectorian-rs/hiko"]
```

The extension is fail-closed:

- Without a table, the extension is not registered. The compiler does not
  know its builtins or modules, so a script that uses them does not compile.
- A table for an extension the binary does not link is an error.
- A `configure` error stops the VM from being built. Both bundled extensions
  reject unknown keys and default every permission to off.

`hiko build-vm` links the extensions a run config turns on into the
generated crate: it depends on their crates, embeds the `[extensions]` tables
in `src/main.rs`, and validates them at startup. It configures each provider
once after successful compilation. When the config selects a provider, pass
`--hiko-path <checkout>` even if its directory is absolute. The generated host
and every selected provider must use the same local `hiko-vm` crate: Cargo treats
path and registry copies as distinct types even at the same version. Relative
provider paths resolve against that checkout. Canonical dependency paths must
be UTF-8 for Cargo.toml. At host build time, pin each
provider’s `Cargo.toml`, `src/` tree and optional `build.rs` with
`hiko_common::provider_source_hash` (see `extensions/fixture-host/build.rs`). Keep
provider code and included files in that tree. The library entry must be under
`src/` and build scripts must be there or at `build.rs`. Generation requires `cli-hash`
for providers and refuses different bytes before writing the crate. This checks
the provider source, not its dependencies or toolchain. Use a trusted checkout
and keep it unchanged through the Cargo build.

Both sealed and unsealed generation require every configured provider in the generating
host. A missing provider or invalid table stops generation; rebuild the host
with that provider or correct the policy. Unsealed generated hosts do not inherit
the distribution’s Std bundle: install the project’s locked packages in the
verified cache, or use `--lock` to embed them for deployment without that cache.

## Native host authority

Rust hosts deny native extensions and raw Rust builtins by default, before
any provider callback including `configure`. Neither a policy nor a script can
opt in. A trusted host explicitly chooses two caps at construction. For
example, the reference distribution uses:

```rust
let host = hiko_cli::NativeHost::Trusted { max_live_calls: 32, max_calls: 100_000 };
hiko_cli::run(PROVIDERS, bundled, host);
```

For embedding, `RunConfig::build_vm(program)?` now returns a `Result` and rejects
extension tables instead of ignoring them. To link providers, pass
`hiko_vm::extension::NativeHost` as the last argument to
`RunConfig::build_vm_with_extensions` or `to_rust_source_for`. Generated Rust
retains that choice. For library exports, `ProviderRegistry::new(exports, host)?`
validates the linked modules and signatures. Use `registry.select(&config)?`
to validate tables. Set `ModuleLoaderOptions::extensions` to
`Extension::compile_surface(&selection.extensions())` when compiling. After
compilation and any strict checks succeed, call
`selection.prepare()?.into_builder(program).build()`. For raw extensions without
a separate validator, `RunConfig::prepare_extensions` configures them immediately
and returns a single-use preparation borrowing the policy.
With a builder, use `VMBuilder::new_with_host(program, host)`
instead of `new`. Handle the registration `Result` from `with_extension`, `register`,
`VM::register_builtin`, `register_builtin_owned` and `register_async_builtin`.
Core functions selected by name do not require this opt-in.
Pass a TOML table to `with_extension`, even for an empty policy. Builder and
catalog checks reserve enough of the 65,536 builtin slots for all core families,
including those disabled here but available in generated hosts. Raw registrations
and extension callbacks share the remaining slots. On a built VM, registration
fails when the actual table is full; a repeated name also needs a new slot.

Each process tree shares both caps. Zero allows no calls. Before a sync
callback or async preparation, admission reserves one live slot and charges
one cumulative call and one unit of host work. The policy's `max_host_work`,
when set, also covers these debits. Refusal starts no callback. Errors and
cancellation after admission never refund work. Queued cancellation releases
the slot; a running job holds it until exit even if its process stops waiting.
Delivered async values normally incur an estimated I/O charge, not a wire-byte
measurement. A late result discarded after cancellation does not, but the
admission debits stand. GitHub instead charges both process output streams,
including discarded bytes and partial reads, without charging the result again.

This is not a CPU or memory sandbox. Configuration runs outside the call
budgets. The per-call debit does not measure arbitrary Rust CPU time, SDK
work, internal allocations, transient memory or RSS. Trust only reviewed code.

### Provider error contracts

Use the shared Std.Result for recoverable provider failures. Preserve the
operation and a typed cause before rendering a message. Keep successful empty
listings distinct from failures, and use Std.Option for missing fields rather
than inventing an empty string. A caller that adds context should map the
error, not turn it into text. See [error handling](../language/error-handling.md).

A host refusal is not a service error. For example, an AWS service can reject
an authorized request; a denied Hiko capability must prevent dispatch. Do not
infer a service failure class from a subprocess's diagnostic text.

The AWS listing operations and GitHub issue operations have checked async
signatures. Registration checks the provider name and signature; delivery
checks the nested Result, tuples, lists and Option payloads. Malformed native
values stop execution. Provider jobs check cancellation and the operation
deadline between commands or pages, and reserve conversion space against
the shared memory limit. SDK-internal allocations are outside this contract.

- `Aws.S3` and `Aws.SQS` return one response. `Aws.CloudWatch` follows the
  paginator, listing metric then composite alarms on each page. Missing
  names, states or queue URLs are invalid responses. Optional fields retain
  present empty strings. Each module owns its Configuration, Transport,
  Service (optional bounded code) and InvalidResponse errors.
- `Github.Issue.update repo number [Issue.set_title title, Issue.close]`
  validates all actions before launching `gh`. The ordered commands and final
  view share one exec deadline. Each stream has its own per-command output
  limit. A failure stops the sequence; `Issue.Update {completed, cause}`
  counts acknowledged actions, not the final view. This promises neither
  rollback nor safe retry. An exit code is not an authentication diagnosis.

## Library modules an extension needs

The project lock determines library identity. The AWS and GitHub distribution profiles embed
verified Std sources for matching locks, so importing `Aws.S3` needs no
module installation, service credentials or network. This does not bundle
other project packages. Sealed artifacts resolve library imports only from
their embedded sources. A script’s embedded project modules are not available
to providers or locked libraries: `Proj` still names the importing owner.
Linked providers supply their own modules.
See [source selection](../language/imports.md). When an extension imports a library module, such as `Std.Result`, it lists it
in `requires`. For a command that takes a script, the project is the
`hiko.toml` in or above the script's directory; `--config` selects policy
only.

Registration parses each linked module, even when its policy table is absent.
Imports must precede other declarations. An import of `Proj.Helper` in
`Example.Main` must name the same extension's `Example.Helper`, not a
file in the user's project. `Proj` is a local alias, not a library package,
so `requires` cannot list `Proj.Helper`. Required names must be importable,
and a lockfile cannot fill in missing modules in the extension's own
packages. A linked provider cannot replace a required library either.
For a missing declaration, registration reports
`undeclared imports or file access` with the importer and full import name.
Extensions cannot import `__Builtin` modules or list them in `requires`.
Use the public library modules instead.

Compilation also checks direct library imports on surfaces supplied by
embedders. A library module's own imports are not checked against the
extension's `requires`. Compiler errors include:

- not in `requires`: `module Aws.S3 of extension 'aws' imports Std.List,
  which the extension does not list in its requires; add it to requires in
  the extension's Extension`;
- no project: `module Aws.S3 of extension 'aws' needs Std.Result, which
  comes from a project's lockfile, but <script> has no hiko.toml in or above
  its directory; create one that declares Std with its version and registry
  (see docs/language/imports.md), then run 'hiko install'`, where `<script>`
  is the script's path, or `this program` when the compile has no entry
  file;
- a lockfile without it: `module Aws.S3 of extension 'aws' needs
  Std.Result, which <lockfile> does not pin; if hiko.toml does not declare
  Std, add it with its version and registry (see docs/language/imports.md),
  then run 'hiko install'`, where `<lockfile>` is the resolved path;
- a project with no lockfile, a lockfile that lacks a declared Std, or a
  lockfile that pins Std while `[dependencies]` declares other packages but
  not Std: the existing cause, then `; if hiko.toml does not declare Std,
  add it with its version and registry (see docs/language/imports.md), then
  run 'hiko install'`;
- a library module's own import that is not pinned: `module 'Option' in
  package 'Std' for named import 'Std.Option' not found in <lockfile>; if
  hiko.toml does not declare Std, add it with its version and registry (see
  docs/language/imports.md), then run 'hiko install'`;
- a lockfile that disagrees with `hiko.toml` on the version or the source:
  the mismatch, then `; run 'hiko install', which fetches the modules and
  rewrites the lockfile from hiko.toml`;
- a `[dependencies]` entry naming an undefined registry: the existing cause,
  then `; add [registries.<name>] to hiko.toml (see
  docs/language/imports.md), then run 'hiko install'`;
- a local package module that fails its hash: `module Aws.S3 of extension 'aws'
  needs Std.Result: <cause>; the source differs from the lockfile's pin, so
  find out why at the registry before 'hiko install' replaces the pin`;
- a pinned module missing from the cache: the module and cache path, followed
  by `run 'hiko install' to populate or repair the module cache`;
- a module file that does not read: `module Aws.S3 of extension 'aws' needs
  Std.Result: <cause>; repair or remove that file`;
- a corrupt cached module: the BLAKE3 failure and cache path, followed by
  `run 'hiko install' to populate or repair the module cache`; compilation
  leaves that entry unchanged;
- an embedded module that fails its hash: `module Aws.S3 of extension 'aws'
  needs Std.Result: <cause>; the artifact's source differs from its pin, so
  rebuild it with build-vm --lock`;
- a `build-vm` artifact that does not embed it: `module Aws.S3 of extension
  'aws' needs Std.Result, which this artifact does not embed; build it with
  --lock and a lockfile that pins Std.Result`. For `build-vm --script`, this
  fails when the artifact is generated, since the script is compiled then,
  and the message starts `the script does not compile with only the embedded
  sources: `.

The check is per module: `import Aws.Config`, which imports nothing, needs
no lockfile. A project that uses `Github.Issue`, `Aws.S3`, `Aws.SQS` or `Aws.CloudWatch`
should declare `Std` in `[dependencies]`. As for other named imports, a nonempty
project dependency map must include it. With an empty map the compiler accepts
the lockfile alone for dependency declarations. With a matching lock the distribution
supplies its sources [without installation](../language/imports.md).

An extension module cannot `use` a file. Linked registration and direct
compilation both report the parser error `use was removed`.

Registration rejects non-function callback signatures, file access and undeclared
imports before selection, even if the script never imports the module. Each
extension’s tests can also call `Extension::undeclared_imports`. It finds direct imports, including those in `let` bodies,
and reports a `use` as `<module> uses <path>; an extension module cannot use
a file`.

A policy governs the running program. Compilation loads only verified local,
cached or embedded modules and cannot fetch from registries or write the cache.
Use explicit `hiko install` to populate or repair it; a denied HTTP/filesystem
script policy cannot trigger compiler networking or cache writes.

## What the core provides

| Hook | Where |
| --- | --- |
| Opaque types and builtin signatures for the type checker | `InferCtx::add_opaque_type`, `InferCtx::bind_extension_builtin` |
| Modules resolved by import name, before the lockfile | `ModuleLoaderOptions::extensions` (`ExtensionSurface`), built by `Extension::compile_surface` |
| Registration of sync and async builtins | `VMBuilder::with_extension`, `VM::register_async_builtin` |
| Configuration | `RunConfig::extensions`, `configured_extensions`, `build_vm_with_extensions` |
| Per-extension state, shared with child processes | `Heap::extension_state::<T>(name)` |
| Native objects behind handles | `Heap::alloc_extension_resource`, `Heap::extension_resource::<T>`, `HostHandleKind::Extension(kind)` |
| Async work on the I/O pool | `IoRequest::Extension`, `BuiltinKind::Async` |

Extension host resources count under `max_host_resources` and under a
per-kind limit keyed by the kind name, for example:

```toml
[limits.host_resources]
aws_s3_client = 4
```

## Writing one

1. Define the builtins and their signatures. Check the policy in the
   builtin, using the state from `Heap::extension_state`, before any side
   effect.
2. Put Hiko modules and all other `include_str!` inputs under the provider’s
   `src/` so the source pin covers them. A module can use the extension's builtins directly. If
   the modules import library modules, list them in `requires` (the AWS
   listing modules list `Std.Result` and `Std.Option`); see
   [Library modules an extension needs](#library-modules-an-extension-needs). Test that the list is complete
   with `Extension::undeclared_imports`.
3. Make `configure` reject unknown keys and default to no permissions.
4. Test the policy without the external service: every refused call fails
   before any I/O.

`crates/hiko-vm/tests/extension.rs` is a small complete example.
