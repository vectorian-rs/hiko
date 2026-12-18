# Imports And Packages

How Hiko programs import local project modules and named library modules, and
how named modules are resolved, fetched, locked, cached, and verified. For
`structure` and `signature`, see [modules.md](modules.md).

## `import`

`import` is the single composition mechanism. `use` was removed by #186;
it stays a reserved word, and the parser reports
`use was removed; use import Proj.<Module> for local modules under src/`.

```sml
import Proj.Util
import Proj.Net.Client
import Std.List
import Std.Option (type Option, Some, None)
```

The parenthesized form also brings the listed names into scope unqualified.
A bare selector exposes a value or constructor. `type Option` exposes only
an existing public type, preserving its arity, identity and opacity. `type`
does not change initialization, expose constructors, or re-export the type.
A type and a constructor with the same spelling can be selected independently.
Each name is selected from that imported source's public interface, not from
a same-spelled structure already visible in the caller. A direct export in
the selected namespace wins; otherwise a unique public structure member with
that final name can be exposed, even when its structure name differs from the
import's last path segment. Missing or ambiguous members and conflicting
unqualified imports in the same namespace are errors. Values and constructors
keep the selected entry's identity and storage on cache hits and diamonds too.

Properties:

- two or more upper-case identifier segments; the first names the package
- `Proj` names the package that owns the importing source: a project file
  resolves under that project's `src/`, a library under its own `modules/`
- top-level only, before the first declaration; imports evaluate in source
  order, and a repeated import executes a module once
- logical name, not path syntax
- library imports resolve through project metadata and lock data,
  fetched over HTTP at install time, verified before use, cached for reuse
- project (`Proj`) modules read mutable project source without package pins

### Imported-source isolation contract

Each named source, including `Proj` and extension modules, sees its own
primitive/protected basis and explicit imports, not its caller's namespace.
Declaring a package dependency permits resolution; the source must still import
the module it uses. Transitive imports are not public exports. For example,
a caller matching `Result.Ok` after importing `Std.Fiber` must also import
`Std.Result` (or `Std.Result (Ok, Err)` for unqualified constructors).

Every import installs the source's cached public interface in the current
caller, including cache hits and diamonds. The interface contains the source's
own public declarations and explicit re-exports, not its private `local`
declarations or its dependencies' namespace. Distinct public import identities
competing for the same name reject rather than silently rebind. Ordinary
lexical declarations can still shadow imported bindings; already compiled
closures retain their earlier bindings. Each source initializes once per
compilation, in dependency/source order.

Inference and codegen share source identity and public interfaces, but retain
one compilation-wide type-variable/work arena and slot/proto/effect-tag arenas.
Expression typing metadata is source-local: identical spans from different
imported lexers cannot choose one another's numeric bytecode instructions.
Failed compilation publishes no program; restoring source visibility does not
refund work or make an aborted compiler reusable. These compiler rules are not
a proof of race-free filesystem confinement or a complete sandbox guarantee.

## HTTP-Backed Library Loading

The library system should load named modules over HTTP.

This applies equally to:

- the standard library
- the prelude
- third-party packages

There is no special local stdlib path. `Std.List` should use the same loader as any other named package module.

The prelude is not auto-injected. It is a normal package module and should be imported explicitly:

```sml
import Std.Prelude
```

### Source-Level Shape

Source code stays simple and versionless:

```sml
import Std.List
import Std.Prelude
```

The source does not embed:

- raw URLs
- cache paths
- integrity hashes
- package versions

Those belong in project metadata and lock data.

Nested module names are supported: `Acme.Net.Client` has lock key
`"Net.Client"` and lives at `modules/Net/Client.hml` in its package;
`Proj.Net.Client` in a project maps to `src/Net/Client.hml`. The resolver
splits on the first `.` for the package and keeps the rest as the module
path. Filesystem resolution requires exact spelling and refuses symlinks
below the owner's source root.

### Published Shape

The intended publishing model is close to the Dhall Prelude store:

- a **versioned package root**
- a **module-per-file layout**
- a **package manifest/index** for browsing and tooling

Example shape:

```text
https://modules.example.com/Std-v0.1.0/
https://modules.example.com/Std-v0.1.0/modules/List.hml
https://modules.example.com/Std-v0.1.0/modules/Prelude.hml
https://modules.example.com/Std-v0.1.0/package.toml
```

This means:

- packages have visible release versions
- modules remain individually addressable
- tooling can browse a package root without downloading everything eagerly

Published modules live under `modules/`, nesting with their dotted names:

- `Std.List` -> `Std-v0.1.0/modules/List.hml`
- `Acme.Net.Client` -> `Acme-v0.1.0/modules/Net/Client.hml`

Listing the `modules/` tree shows the entire package surface at a glance.

### Manifest, Locking, And Integrity

Named imports resolve through the project manifest and lockfile.

The project manifest (`hiko.toml`) declares dependency intent:

```toml
[defaults]
lockfile = "hiko.lock.toml"

[registries.local]
url = "http://127.0.0.1:8000"

[dependencies]
Std = { version = "0.1.0", registry = "local" }
Hash = { version = "0.1.0", registry = "local" }
```

`defaults.lockfile` is resolved relative to the directory containing
`hiko.toml`. Named imports search upward from the entry file for `hiko.toml` and
then use that one configured project lockfile. Entry-file-relative lockfiles are
not part of the model.

A project is the nearest `hiko.toml` above the canonical script path. A symlink
to a script keeps the target's project identity. Without `--config`, `run` and
`check` use that project's policy registry and require the canonical working
directory to be inside that project. Running from elsewhere requires an explicit
manifest, for example `hiko run --config /path/to/hiko.toml --policy core script.hml`.
`--config` selects policy authority; imports still use the script project's
lockfile. `hiko install` and `hiko lock verify` take no script, so `--config`
names their project.

`run` requires a policy even for programs using only core builtins. Register a
named policy such as `policies/core.policy.toml` in `hiko.toml`. The repository's
`core` policy explicitly grants the former core surface, including stdio,
environment access and process operations; an empty policy grants no optional
capabilities. `check` can type-check without a policy and never
executes the program. Policy paths, like lockfiles, must remain inside their
manifest directory, including resolved symlinks. A malformed policy reports its
path, line, column and reason without printing its source line. The `entry` field
inside a policy and filesystem capability folders still use the working directory.

The lockfile must stay inside the directory that holds `hiko.toml`, so
subprojects cannot share `../hiko.lock.toml`. Each command checks this when it
reads the manifest, even for a script with no import: `hiko run`, `hiko check`,
`hiko inspect-work`, `hiko install` (also with `--check`), `hiko lock verify`
and `hiko build-vm --lock`. `hiko install` then writes nothing. A path that
leaves the directory is rejected:

```text
project manifest '<manifest>' sets lockfile to '<value>', which is outside its directory; use a path inside it
```

This covers a relative or absolute path outside the directory, a `..` below the
deepest directory that exists, such as `new/../../planted`, and a final symlink
that leaves the directory, also at the default name `hiko.lock.toml`. A
dangling symlink cannot be shown to stay inside, so it is rejected too, with its
own error. A missing path inside the directory passes this check; a program that
needs that lockfile fails with the missing-lockfile error. A script's `hiko.toml`
that cannot be read or parsed fails the command, even for a script with no
import. `hiko build-vm --script` checks the script's project as well.

A `hiko.toml` or lockfile that does not parse gives its path, line, column and
reason, and no source line, so an error cannot print a line of a file the path
reaches. The reason can still quote a value, as in `invalid type: string "x"`.

A published `package.toml` names its allowed dependency packages explicitly,
including any extension packages it imports. An empty list is required when it
has no dependencies:

```toml
name = "Acme"
version = "0.1.0"
dependencies = ["Std", "Github"]

[modules]
"Net.Client" = "blake3:..."
```

These names grant import access, not runtime capabilities. The root project still
pins every installed library's version and registry; installation does not solve
or fetch transitive dependencies. Extensions must be supplied by the selected
host configuration when an imported module needs them.

The lockfile (`hiko.lock.toml`) records exact resolved package roots, per-owner
dependency lists and module hashes:

```toml
schema_version = 1

[packages.Std]
version = "0.1.0"
base_url = "https://modules.example.com/Std-v0.1.0"
dependencies = []

[packages.Std.modules]
Prelude = "blake3:..."
List = "blake3:..."
ListExtras = "blake3:..."
```

Resolution is **strict**:

- if a named import is missing from `hiko.lock.toml`, compilation fails
- if `hiko.toml` declares dependencies, every locked package must be declared
- dependency versions must match between `hiko.toml` and `hiko.lock.toml`
- dependency registries must exist in `hiko.toml`
- the locked package `base_url` must match `<registry-url>/<Package>-v<version>`
- every package manifest and lock entry requires `dependencies`, even when empty;
  missing metadata is an error, never permission to inherit the root's dependencies
- a library may import itself, compiler-owned modules and packages in its own
  dependency list; a root-only pin does not authorize another library's imports
- package names are upper-case identifiers other than `Proj` or `__Builtin`;
  lock/embedded packages cannot shadow linked extension packages
- sealed modules retain their locked version, base URL and dependency list, so
  embedded imports enforce the same boundary without reading a lockfile
- the compiler does not silently resolve, rewrite, or update the lockfile during ordinary builds

Important points:

- **`hiko.toml` is intent**: package names, versions, registries, defaults, and policies
- **`hiko.lock.toml` is exact identity**: resolved package roots and per-module hashes
- **BLAKE3 is the actual byte-level authority**

Version tells us what release we intended to use. The package base URL tells us
where the release lives. The BLAKE3 hash tells us whether the bytes of an
individual module are exactly the bytes we locked.

### Installing

`hiko install` writes the lockfile from the manifest. It is the only command
that changes `hiko.lock.toml`; compiling never does.

```sh
hiko install            # the hiko.toml found upward from the current directory
hiko install --check    # write nothing; fail if the lockfile is out of date
```

For each `[dependencies]` entry it:

1. fetches `<registry url>/<Package>-v<version>/package.toml` and checks that
   it names that package and version and has a valid explicit dependency list;
2. downloads every module the package lists and checks each against the
   package's BLAKE3 hash;
3. stores each module in the module cache, where the loader finds it.

Then it records each package's dependency list and every module in the lockfile, and prints
one line per difference from the lockfile it replaces (`+` added, `-` removed,
`~` changed). If any package or module fails to download or verify, nothing is
written. If storing a module in the cache fails, the lockfile is not written;
modules stored before the failure stay in the cache, which is safe because the
loader checks every cached module against its hash when it reads it. Packages
are locked whole, as `package.toml` lists them; there is no per-module
selection. A package removed from `[dependencies]` is removed from the
lockfile, and with no dependencies left the lockfile lists no packages. An
existing lockfile that does not read (a merge conflict, an unknown schema) is
replaced, with a line saying so. Package names must be identifiers and versions
may hold only letters, digits, `.`, `-` and `+`, since both become part of the
package URL.

A module already in the cache is not downloaded again if it still matches its
hash. Only `hiko install` downloads a missing or corrupt cached copy. With an
unchanged registry manifest, repairing the cache leaves the lockfile pins unchanged.

`--check` is for CI: it reads only the package manifests, compares the
lockfile they give with the one on disk, writes nothing, and exits nonzero if
they differ, including changes only to a package's dependency list. `hiko lock
verify` checks the modules themselves. To migrate an older lockfile, publish an
explicit `dependencies` list in every package manifest and run `hiko install`;
ordinary compilation never upgrades missing metadata implicitly.

### Cache Model

For a locked module, a live compiler first checks any explicit local override,
then a [matching host bundle](#extensions), then the installed cache if no
bundle identity matches. Verification failure at any step is terminal.

Compilation is offline and reads the cache without changing it. `run`, `check`,
and `build-vm` never fetch modules, create cache directories, remove corrupt
entries or populate the cache. For a missing or corrupt cache entry, the diagnostic gives
the module and cache path. Run `hiko install` to repair the cache. For a bundle
pin or dependency mismatch, use the matching lock or rebuild the distribution.
For corrupt bundled bytes, replace or rebuild the distribution.
Script HTTP/filesystem permissions do not authorize compiler network access or
cache writes. For sealed library imports, see [Generated Artifacts](#generated-artifacts).

Default cache location:

```text
~/.hiko/lib-cache/
```

A project can choose its own directory in `hiko.toml`. A relative path is
resolved against the directory that holds `hiko.toml`. Unlike the lockfile, the
directory can sit outside the project and be shared: every cached module is
checked against its lockfile hash on load.

```toml
[defaults]
lockfile = "hiko.lock.toml"
lib_cache = ".hiko-cache"
```

An embedder that sets `ModuleLoaderOptions::cache_dir` overrides both. The
order is: `ModuleLoaderOptions::cache_dir`, then `[defaults] lib_cache`, then
`~/.hiko/lib-cache/`.

Cache entries are keyed by the locked identity of the module, the file name
being `{blake3(url)}-{hash}.hml`:

- resolved module URL
- integrity hash

### Verification Model

Integrity is checked at both boundaries:

1. install verifies bytes fetched over HTTP before storing them
2. compilation verifies every cached or local package module it reads

That means cached content is not trusted just because it already exists locally.

For an embedder's `ModuleLoaderOptions::local_package_root`, the live loader and
`build-vm` source collection also check every component below that configured
root: the versioned package directory, `modules/`, nested directories and file.
Spelling must match exactly; symlinks (including dangling links and links whose
target stays inside the root) are refused before reading source or falling
back to another source. A wrong-case local path is also an error, even if a valid
cached copy exists. Only a genuinely absent local module falls through to the
next source in the [resolution order](#cache-model).

Pinned modules cannot contain the removed `use` keyword, including inside
`let`, `local`, functions, or structures. Their tokens are checked before
parsing, type inference, or reuse of an inferred module, so the refusal names
the module rather than hiding behind a parse error. Comments and string
contents do not count. This rule also applies to transitive imports, verified
local package sources, and modules embedded by `build-vm`.

Verified modules have a separate compiler-cache identity from mutable project
(`Proj`) modules, even at the same canonical path, so loading one as project
source cannot make a later named import reuse an unverified program.

Failure behavior should be explicit:

- valid cache hit, registry stopped -> proceed
- missing cache entry -> fail with `hiko install` guidance; no network or writes
- fetched bytes do not match their pin -> install fails before storing them
- corrupt cache entry -> compilation fails and preserves it; install repairs it explicitly

There should be no silent lockfile update or automatic hash rewrite on mismatch.

Use the lock verifier to proactively check every locked remote module, not just
modules imported by the current program:

```sh
hiko lock verify --config hiko.toml
```

The command fetches every locked module, recomputes BLAKE3, and exits nonzero on
any remote drift or manifest/lockfile inconsistency.

The intended security model is:

- **non-keyed BLAKE3 for integrity**
- optional **signatures** later for publisher authenticity

We do **not** want keyed hashes as the primary package trust model. Shared-secret MACs are the wrong primitive for public library distribution.

The cache should be treated as **untrusted storage**. Verification on reuse is not an optimization detail; it is part of the security model.

## Generated Artifacts

`hiko build-vm` can embed locked libraries in the generated binary (#59).
Resolving those imports needs no runtime lockfile, cache or network access.
The script’s own network and filesystem access still depends on its policy:

```sh
hiko build-vm run.toml --lock hiko.lock.toml                    # scripts from the command line
hiko build-vm run.toml --lock hiko.lock.toml --script main.hml  # exactly this program
```

- `--lock` embeds every module in the lockfile. Each is read through the
  normal loader and checked against its BLAKE3 hash. Locked library imports
  resolve only from these copies and are verified again on import. Selected
  linked providers still supply their own modules, even without `--lock`.
- `--script` also embeds the entry script. The binary runs only that program
  and refuses any argument. `build-vm` checks the entry against the sealed
  libraries and selected providers. A missing module fails at generation time.
- With `--script`, the compiler follows project imports from the script's own
  project, not the lockfile's directory. It snapshots just the reached
  `Proj` sources, then checks the script again using only embedded inputs
  and linked providers. Project files are readable in `sealed/project/`;
  use a fresh output directory if it already exists. There is no runtime
  fallback to disk. A `--lock`-only binary still rejects project imports.
- The generated `src/embedded.rs` lists every module with its hash, and the
  generated `build.rs` checks these hashes and the generation-time BLAKE3
  hash of `sealed/main.hml` (when present). A mismatch stops the build.
  The binary embeds the verified copies in `OUT_DIR`, not a second read of
  the originals. The generated Rust and build environment must be trusted.
- The generated crate uses `hiko-compile` without the HTTP loader
  (`loader-embedded` only), so the artifact has no code to fetch modules.

Sources are embedded, not compiled bytecode: the generated crate stays
readable, and there is no serialized bytecode format to trust.

## Extensions

An extension's modules import library modules through the project's
lockfile too. A host may bundle verified package bytes. An explicit local
package still takes precedence. Otherwise a matching locked name, version and
base URL must also match the complete module hash map and dependency edges;
a mismatch or corrupt source fails without cache or network fallback. Other
identities keep their usual resolution. Bundling adds no dependency edges,
project permissions or extension imports. Sealed artifacts never consult the
host bundle. See "Library modules an extension needs" in
[extensions](../architecture/extensions.md).

## What Is Next

The remaining library/import work includes public integration blockers and
operational hardening:

- make `local_package_root` (used by `build-vm` and tests) exclusive: today a
  module missing from it falls through to the next verified source
- embed only the modules a `--script` program imports, not the whole lockfile

## Package Contract

[#210 rev 5](https://github.com/vectorian-rs/hiko/issues/210) prepared the
owner metadata and resolver interfaces below;
[#186](https://github.com/vectorian-rs/hiko/issues/186) activated them and
migrated the repository in one change.

### Names And Ownership

```sml
import Proj.Util
import Proj.Net.Client (connect)
import Acme.Net.Client
```

Each segment is an upper-case identifier. `Proj` means the package that owns
the importing source: a project file uses that project's `src/`, a library uses
its own `modules/`, and an extension uses its own supplied modules. A library
can never use `Proj` to reach the consuming project's files.

- `Proj.Net.Client` in a project maps to `src/Net/Client.hml`.
- The same import in library `Acme` maps to `modules/Net/Client.hml` in `Acme`.
- `Acme.Net.Client` names that published package, with lock key `"Net.Client"`.
- A library's published name and `Proj` select the same owner and module identity.
- The local project's display name is not an import prefix.

`Proj` is reserved only as an import prefix; a constructor or structure can
still be named `Proj`. Published/dependency/extension packages cannot claim
`Proj` or `__Builtin`, and package/extension names cannot collide. `__Builtin`
continues to identify compiler-owned modules; metadata cannot confer their
private datatype or builtin authority.

### Dependencies And Sources

Each published `package.toml` declares its dependency package names, including
extensions it needs. Installation records each owner's allowlist in the
reviewed lockfile. The root project's `hiko.toml` explicitly pins all installed
versions and registries; this adds no transitive version solver. A library may
import itself and its declared dependencies. Extension library imports must
also satisfy the extension's exact `requires` list.

Only locked `Std` may import any `__Builtin` module. Locked `Hash` and `Http` may
import only `__Builtin.Hash` and `__Builtin.Http` respectively. This applies to
plain and selective imports, including inside `Proj` modules. Projects and
extensions cannot import these modules or list them in extension `requires`.
Use the public modules instead, e.g. `Std.String` or `Hash.Blake3`.

This protects library signatures, not package authenticity. The host trusts
the exact package name in the reviewed lock, embedded metadata or catalog
identity. Locking a custom `Std` gives that code the same access. Compiler-owned
source retains access. Rust tools testing raw interfaces can explicitly use
`Compiler::compile_with_internal_builtins` for an ownerless entry only. This
does not change capability checks and is unavailable to scripts and CLI builds.

Ownership comes from the canonical project root or validated package identity,
not from a source file's cache location, contents or claimed name. Both compiler
passes and cached imported programs retain it. Identical local module names in
two packages remain distinct. Entry scripts participate in cycle detection;
repeated imports execute a module once.

New filesystem resolution requires exact spelling and refuses symlinks below
the owner's source root. Missing modules name the owner and expected path;
undeclared imports name the dependency to declare. Compilation remains offline
and hash-checks locked sources. Local runs read mutable project source without
package pins. [Script builds](#generated-artifacts) pin reached project modules
separately from locked libraries, not the entire `src/` directory.

### Public Cutover And Acceptance Matrix

#186 made imports top-level and before the first declaration. Imports evaluate
in source order. `use` remains a reserved word and reports removal guidance;
there is no compatibility inclusion path. Parser, EBNF, tree-sitter, formatter,
metadata writers, sealed artifacts, programs and hashes migrated together.

| Preparation evidence in #210 | Public integration evidence in #186 |
| --- | --- |
| Project and two libraries resolve equal and nested names within their own owners | Run/check accept the new grammar and resolve the same programs |
| Dependency allowlists, collisions and reserved package names are validated | Install writes the approved metadata; missing/invalid metadata fails explicitly |
| Exact paths, symlink refusal, entry cycles and once-only identity are tested | CLI errors and parser/tree-sitter/formatter behavior agree |
| Cache, local-package, embedded and extension fixtures retain identity/integrity | Sealed programs use only embedded library sources; denied capabilities remain denied |
| Existing source syntax/formats and workspace checks pass unchanged | One inventory migrates imports, builtins, policy keys, fixtures, docs and hashes |

New diagnostic contracts include:

```text
module <import> is missing from package <owner>: expected <path>
package <owner> cannot import <import>: declare <package> as its dependency
import must come before the first declaration; move it to the top of the file
use was removed; use import Proj.<Module> for local modules under src/
import Proj.<Module> requires an owning package; create hiko.toml
```

Existing hash/install/cycle diagnostics and parser spans are preserved. #210
does not add a general resolver-span redesign or activate these public errors.
