# Predictable imports without environment activation

> The convenience of scripting, the reproducibility of compiled projects, and the explicit authority model of a sandboxed runtime.

Research proposal, **not implemented**. Baseline: main `c5368a0`. The
[import contract](../language/imports.md) still governs Hiko.

## What should stay the same when I move my terminal?

> A Hiko program should resolve its dependencies from its own source location, manifest and lockfile, independently of the caller's working directory, shell environment and unrelated installed packages.

More precisely: given the same canonical entry, project tree, manifest, pins,
toolchain, host providers and explicit loader inputs, changing the caller's
working directory or activating another tool's environment must not select a
different source. Missing or corrupt required inputs should fail, not reroute.
Project files are mutable; the lockfile does not pin them. This is a rule for
**selection**, not a promise of availability, identical outputs or permission
to execute. A lockfile is not a sandbox.

Hiko already finds the nearest manifest above the canonical script and compiles
offline. The [CLI policy check](../../crates/hiko-cli/src/policy.rs) deliberately
refuses implicit policy selection from outside the script project. Keep that
refusal: explicit `--config` selects policy authority, not a new import root.
The script must not silently choose its own grants. See
[project boundary tests](../../crates/hiko-cli/tests/project_boundary.rs).

## One inventory tool, three questions

| Where does this code belong? | Today | Candidate |
|---|---|---|
| Beside `scripts/aws/main.hml` | Put the helper in `src/Aws/Report.hml` and import `Proj.Aws.Report` | Put it in `scripts/aws/Report.hml` and write `import Local.Report` |
| Shared project code | `import Proj.Config` maps to `src/Config.hml` | Unchanged |
| Another package | `import Std.Result` uses the owner's declared dependency | Unchanged; external does not mean fetched at run time |

These are three explicit references, **not an ordered search**. Local and
project files share an owner. A library's `Proj` still means that library, never
the consuming project. Locality neither enforces privacy nor grants privileges.

### External libraries: share the download, not the dependency decision

Keep the existing [cache model](../language/imports.md#cache-model). Sibling
helpers should use the importing project's dependencies, not get their own
installations. Separate projects can pin different versions without activating
an environment. A cache hit cannot add a dependency, authorize an import or
grant a runtime permission.

For registry modules, the default is one source cache per user at
`$HOME/.hiko/lib-cache/`. The [repository manifest](../../hiko.toml) explicitly
sets `[defaults] lib_cache = ".hiko-cache"`, so separate checkouts of Hiko do
**not** share that default. Omit the setting for normal per-user sharing, or
point projects at the same trusted cache directory. Relative paths start at
the manifest, not the calling shell's working directory. Changing `HOME` may
change availability, not which bytes satisfy a pin.

The [cache key](../../crates/hiko-compile/src/compiler/cache.rs) combines the
resolved module URL's hash and the expected source hash. Equal content at two
URLs gets two entries. This shares source files, not compiled modules, live
state or policy. [Install](../../crates/hiko-cli/src/install.rs) still checks
registry metadata; a verified hit skips the module download. Ordinary checks
verify cached bytes against the project's lock and never fetch repairs.

**Three-project probe on c5368a0.** Give A, B and C separate manifests and
locks but one empty temporary home. Serve a one-module Std 0.1.0 package on
loopback using the repository's Result source and pin. Declare Std in A and B;
in C declare only Other, serving identical bytes under its own package URL.
Run `hiko install` in order, then `hiko check --strict --policy core main.hml`
with `import Std.Result` in each. Observed registry requests and results:

| Project | Manifest requests | Module downloads | Check |
|---|---:|---:|---|
| A | 1 | 1 | OK |
| B | 1 | 0 | OK |
| C | 1 | 1 | Refused: Std absent from C's lock |

Two cache entries remained. Replacing the shared Std entry with invalid bytes
made both A and B fail BLAKE3 verification. Reinstalling A fetched the module
again; B then passed without reinstalling. No check contacted the registry.
Sharing also shares the impact of deletion or corruption: use a private cache
when independent availability matters. This sequential probe did not test
concurrent writers or native provider installation.

### Preferred design: reserve `Local` in import paths

Use the existing dotted import form and selectors. For example, a project
script could import a sibling, shared project code and a declared package:

```sml
import Local.Report
import Local.UserId (type UserId)
import Proj.Config
import Std.Result (type Result, Ok, Err)
```

This proposal adds a resolution rule, not a keyword or grammar production.
The [parser](../../crates/hiko-syntax/src/parser/decl.rs) already accepts the
spelling. Only the leading `Local` is special: `Proj.Local.Report` still names
project code. `Std` remains an ordinary package and `__Builtin` stays restricted.

### Compatibility gate: never redirect an existing dependency

[Package validation](../../crates/hiko-compile/src/package.rs) permits a package
named `Local`. The [resolver](../../crates/hiko-compile/src/compiler/resolve.rs)
treats `Local.Report` as a named import. With the root manifest, lock and policies
copied to a scratch project, a sibling `Report.hml` and no such dependency,
`hiko check --strict --policy core scripts/main.hml` reported package `Local`
not found. `Proj.Report` expected `src/Report.hml`. After placing it there,
checking the absolute script from outside failed without explicit authority
and passed with `--config /absolute/project/hiko.toml` and the core policy.

Reserving `Local` could redirect an existing dependency to a mutable sibling.
Choosing based on whether a package was installed would be worse. No tracked
`.hml` import of `Local.*` was found at this baseline; that says nothing about
external projects. Treat the reservation as a breaking change. At an explicit
version boundary, reject conflicting package and provider names in manifests,
locks, catalogs and embedded metadata **before looking for a sibling**. Name
the conflict and show how to migrate: rename the external package or provider
namespace, update imports and declarations, regenerate locks and rebuild
artifacts. A missing sibling must never fall back to a package.

If older inputs cannot be distinguished safely, keep today's `Proj` layout
until there is a migration path. A separate `import local Report` form would
avoid the name collision but require new grammar; it is not the preferred design.

## What other ecosystems teach us

### Python: why creating a fresh venv may not fix an import

A [venv](https://docs.python.org/3.13/library/venv.html) selects an interpreter environment and normally isolates installed
packages. Activation mostly makes its executables win on `PATH`; invoking the
interpreter directly also works. Environments are generally recreated rather
than moved. Neither activation nor isolation establishes which source tree a
bare import means, or locks dependency versions.

CPython first consults [the module cache and import machinery](https://docs.python.org/3.13/reference/import.html). For ordinary
path-based modules the default [search path](https://docs.python.org/3.13/library/sys_path_init.html) starts with the script directory
for a file, but generally the working directory for `-m`. `PYTHONPATH` can affect
multiple environments. [Site initialization](https://docs.python.org/3.13/library/site.html) can add paths and run executable
lines in `.pth` files. A matching local file may mask an installed package;
this is not a claim that files override builtins or all import hooks.

**Reproduction, CPython 3.13.10.** From a clean directory, create an empty
`pkg/__init__.py`, `report.py` with `name="root"`, and `pkg/report.py` with
`name="sibling"`. Each row uses a new process. Observed results:

| File and contents | Run by filename | Run as module from root |
|---|---|---|
| `pkg/main.py`: `from . import report; print(report.name)` | `python3 pkg/main.py` → no known parent package | `python3 -m pkg.main` → sibling |
| `pkg/top.py`: `import report; print(report.name)` | `python3 pkg/top.py` → sibling | `python3 -m pkg.top` → root |

[PEP 366](https://peps.python.org/pep-0366/) explains the package context. Switching to a bare import to fix
the first failure can produce the second, silent change. In another probe,
`pkg/again.py` printed `__name__` and imported `pkg.again` only when running as
`__main__`. `python3 -m pkg.again` printed both names: **two initializations**.
That can split registries and class identity. See the [historical analysis](https://peps.python.org/pep-0395/)
(withdrawn proposal, not language authority) and the import reference above.

A separate test: create `python3 -m venv --without-pip .venv` and run from an
empty child directory, without activation:

```sh
PYTHONPATH="$PWD/.." ../.venv/bin/python -c 'import report; print(report.name)'
PYTHONPATH="$PWD/.." ../.venv/bin/python -E -c 'import report; print(report.name)'
```

The first printed `root`. The second and an `-I` control failed with
`ModuleNotFoundError`. [Isolated mode](https://docs.python.org/3.13/using/cmdline.html) also removes ordinary sibling discovery;
it is not a drop-in fix for every script.

Useful mitigations: [a src layout](https://packaging.python.org/en/latest/discussions/src-layout-vs-flat-layout/) exposes packaging mistakes, explicit relative
imports plus `-m` preserve package context, and [uv](https://docs.astral.sh/uv/concepts/projects/sync/) can manage locking and
sync automatically. [PEP 723](https://peps.python.org/pep-0723/) and [uv scripts](https://docs.astral.sh/uv/guides/scripts/) support dependency metadata
beside a script. These address different problems. Do not copy automatic sync
into Hiko execution or infer a dependency directory from the cwd. The rejected
[PEP 582](https://peps.python.org/pep-0582/) is a useful comparison: a local package search directory is not an
explicit reference to one sibling.

### Rust: declaration is separate from bringing a name into scope

[Rust modules](https://doc.rust-lang.org/reference/items/modules.html) form a logical tree. At the crate root `mod report;` normally
loads `report.rs` or `report/mod.rs`; [use](https://doc.rust-lang.org/reference/items/use-declarations.html) binds an existing path. With rustc
1.99.1, compiling an absolute `main.rs` from another directory with `mod report;`
and printing `report::NAME` found the sibling constant. Adding an empty
`report/mod.rs` produced E0761 instead of silently choosing one. Keep the
refusal, not two conventions. Nested modules and explicit path attributes mean
Rust is not simply relative to the importing file.

[Cargo dependencies](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html) are separate. [--frozen](https://doc.rust-lang.org/cargo/commands/cargo-build.html) combines locked and offline;
it does not freeze path dependency contents or eliminate [hierarchical Cargo configuration](https://doc.rust-lang.org/cargo/reference/config.html)
from the invocation directory and ancestors. Hiko should distinguish dependency
identity, mutable source and host configuration too.

### OCaml: a compilation unit is not a directory search policy

An OCaml [compilation unit](https://ocaml.org/manual/5.3/compunit.html) has a module interface and implementation.
[ocamlc](https://ocaml.org/manual/5.3/comp.html) resolves free module names via compiled interfaces on its search path.
A reference to `Report` alone does not tell you which build target supplied it.
[Dune libraries](https://dune.readthedocs.io/en/stable/reference/dune/library.html) are wrapped by default to avoid top-level collisions;
[unqualified subdirectories](https://dune.readthedocs.io/en/stable/reference/dune/include_subdirs.html) flatten names, so two `Report` units conflict
within that group. Qualified grouping is an alternative. An [opam switch](https://opam.ocaml.org/doc/man/opam-switch.html)
selects an installation context; a local switch can depend on cwd and overrides.
Borrow explicit grouping, not implicit environment selection. This comparison
is documentation-based; OCaml and Dune were not installed for these probes.

## Proposed plan and stop conditions

No implementation approval is implied. Preserve the owner checks from #210,
the removal of path imports in #251 and the sealed-source guarantees of #259.

1. **Establish need.** Compare an inventory tool and a validated-ID example
   under today's project layout, a self-contained subproject and a sibling
   layout. Move each tool, run from a second directory with explicit policy
   and remove one helper. Record edits, new manifests and diagnostics.
   Stop if documentation and the existing layouts solve both cases.
2. **Verify the reservation before adding lookup.** Test a dependency and a
   provider named `Local` separately, with and without a sibling. Require the
   same migration diagnostic in both layouts. Start with one exact-case sibling name, project-owned
   files only, nearest manifest required. No parent paths, recursive search,
   new registry, implicit manifest, library, provider or anonymous-source
   sibling lookup. Each nested import uses its own importing file. Reject
   symlinks below the trusted root, escapes, case aliases and owner changes
   before reading. Canonicalizing a string alone does not address concurrent
   file replacement; review host filesystem guarantees before shipping.
3. **Prove one identity across routes.** Key a source by owner and validated
   project-relative location, not import text, basename or content alone.
   A helper under `src/` reached by both forms must initialize once and share
   opaque types. Identical helpers in two tool directories must stay distinct.
   Test entry cycles, diamonds, selective imports, spans, isolation, work
   limits, repeated failures and missing files with decoys in every other
   scope. A denied or missing sibling must not trigger package resolution.
4. **Gate the public cutover.** Extend [project inventory tests](../../crates/hiko-compile/src/compiler/tests.rs)
   and the sealed representation together: capture only reached helpers,
   preserve distinct locations without host absolute paths, verify hashes and
   reject missing or corrupt embedded sources with no disk fallback. Compare
   live and sealed type identities, initialization order and policy denials
   after removing the source tree. Do not ship the reservation until compiler,
   formatter, editor grammar, documentation and artifacts agree. Test older
   artifacts explicitly; version any incompatible format separately.

Compare normalized source identities and hashes, not just output, across
working directories, entry symlinks, clean and unrelated populated caches,
changed shell variables and explicit provider inputs held fixed. A missing
pin or corrupt cache without another selected source must fail offline.
Record outside-project refusal separately from import failure. An optional
future resolver explanation should show the importing file, owner, logical
source and rejection reason without running guest code; it is not required
to decide whether sibling imports are worth adding.
