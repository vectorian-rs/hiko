# Build the user documentation site in Hiko

**Design proposal, not a published site.** A reader looking for the first matching
item should be able to find `List.find`, see when it stops, understand the cost
and run an example without reading compiler documentation. An agent should be
able to retrieve those same facts by symbol, without scraping HTML.

## What the reader sees

Use one static site per version. Show the version, source revision and API search
on every page. Keep unreleased builds separate from releases. Do not equate the
language version with a package version such as `Std-v0.1.0`.

| Reader's question | Destination | Starting material |
| --- | --- | --- |
| How do I write my first script? | Book: first result, then types, composition, errors and permissions | [Quick start](../../README.md#quick-start) |
| How do I solve this task? | Examples with inputs, policy, output and failure cases | [Examples by topic](../../examples/README.md#examples-by-topic) |
| What does the language guarantee? | Reference, with draft sections visibly marked | [Language topics](../language/index.md) |
| Which function should I call? | Standard library by module, symbol and signature | [Library index](../../libraries/index.html) |
| Where does code come from? | Projects, pinned packages, cache and offline use | [Import rules](../language/imports.md) |
| What can a script do? | CLI, grants, limits and host-supplied extensions | [Builtins](../builtins/index.md) and [extensions](../architecture/extensions.md) |

Explain early that Rust host builders supply native integrations and own their
platform dependencies. Importing an interface does not authorize an operation.
Include a short agent route from a task to a symbol, an example and its policy.
Keep contributor instructions, design proposals and historical measurements out
of default API search. Link to evidence without presenting it as a current rule.

## Example reference entry

> **Std.List.find** · `(a -> Bool) -> List(a) -> Option.Option(a)`
>
> **Callback effects** · **Eager** · **Short-circuit** · **O(n) + predicate costs**
>
> Return the first match, or `None`. On `[1, 4, 7]` with `x > 3`, the predicate
> sees `1` and `4`, never `7`. An empty list makes no calls.
>
> **Cost model (unmeasured):** for `n` elements and `k` visited, at most `n`
> predicate calls. Traversal takes O(1 + k) work, worst case O(1 + n), plus
> the sum of those calls' costs. Constant auxiliary traversal space and result
> wrapper size, excluding the existing input and predicate resources. The list
> argument is already evaluated; stopping early does not defer its construction.

This is a proposed presentation, based on the [implementation](../../libraries/Std-v0.1.0/modules/List.hml)
and [callback tests](../../crates/hiko-vm/src/vm/stdlib_growth_tests.rs), not a new benchmark.
Show the summary first. Then show runnable examples, costs, failure modes,
required permissions, related operations, source and verification links.
Use text labels with optional color and icons. Never rely on color, hover or
emoji. Require semantic headings, visible focus, sufficient contrast, keyboard
navigation and a readable layout at 200% zoom.

## Who generates what?

**Hiko generates all site HTML.** It also owns navigation, symbol pages, badge
selection, cross-links, search data and the public JSON catalog. Do not render
pages in Rust and pass them through Hiko. Start with a proposed `tools/docs/`
Hiko project using the [offline report](../../benchmarks/report/README.md) as a
precedent for validated input and deterministic output.

1. **Rust exports facts.** Reuse the compiler interface traversal behind the
   [inventory test](../../crates/hiko-compile/src/compiler/tests/public_library_inventory.rs).
   Export owner, namespace, kind, public name, type parameters, signature,
   source location, build features and known native requirements. Keep public
   spelling alongside normalized types. Never expose a private representation
   as an importable type. Tree-sitter highlighting is not visibility evidence.
2. **Authors supply meaning.** Keep descriptions and structured contracts with
   the owning module's documentation. Extract them once. Reference executable
   examples and evidence by stable ID. Do not duplicate inferred signatures.
   Changing a pinned module's comments requires normal package and lock review.
3. **Hiko joins and validates.** Read a versioned, closed JSON input with a
   bounded page manifest, compiler facts, contract records, example results and
   structured prose blocks. Use a standard Markdown parser for input blocks,
   not a second language parser or pre-rendered HTML. Reject unsupported nodes,
   unknown versions, duplicate decoded keys, missing and orphaned records.
4. **Hiko renders.** Sort by package, module, namespace and symbol. Emit one
   requested page or data file to checked stdout per invocation. Use stable
   relative links and distinct type/value anchors even for identical names.
   Emit a static alphabetical index and local search data for exact symbols,
   signatures, text, effects and capabilities. Basic browsing must work under
   `file:` without JavaScript, network requests or a search service.
5. **The build driver stages files.** Pass only known page IDs, not arbitrary
   paths. Bind each to a unique destination under a fresh output root. Reject
   absolute paths, traversal, symlinks and case collisions. Verify status,
   expected structure, nonempty output and the complete link graph before
   replacing a good build. Stop on truncation or write failure, including the
   [stdout case](https://github.com/vectorian-rs/hiko/issues/410).

Grant the renderer only staged input reads, needed pure operations and stdout.
Set finite work, heap, input, output and page-count limits. Test each boundary
and one beyond it before expanding the corpus. Escape text, code and attributes
by context. Validate links separately: allow checked local targets and explicit
HTTPS references, never raw HTML, executable URLs or inline event handlers.
Keep search records as data, not interpolated script. Never execute example text
as part of rendering. Do not deploy from an untrusted PR build.

## Contract checks

Use a versioned schema. Key each record by package version, module, namespace
and exported name. Require a summary, example and source for every entry.
Aliases may reference a canonical contract; reject cycles and signature drift.
For **every public function**, including function-valued aliases, require:

| Field | Rule for the generator and reviewer |
| --- | --- |
| Effects | `PURE`, `CALLBACK-DEPENDENT` or `EFFECTFUL`. Record nondeterminism, native requirements and policy grants separately. Distinguish creating a closure from invoking it. |
| Evaluation | `EAGER` or `LAZY` for the specified application. Record deferred callbacks, order, count and short-circuit conditions. A conditional fallback does not make argument evaluation lazy. |
| Consumption | For sequence APIs specify `TERMINAL`, `RECOMPUTES`, memoization, materialization and `UNBOUNDED` where applicable. Explain infinite-input behavior; do not imply budgets are disabled. |
| Outcomes | Distinguish absence, recoverable errors, external blocking, cancellation and terminal runtime refusals. A sequence consumer is not a runtime refusal. |
| Runtime complexity | Define input units and worst-case work. Include callback costs, relevant best/amortized cases and external waits separately. `External` alone is not a cost model. |
| Space | Separate auxiliary, output and stack growth. State sharing, temporary collections and retained input where relevant. |
| Evidence | Require an algorithmic explanation, assumptions and linked checks. Distinguish reviewed models, tested behavior, measured growth and scoped proofs. |

For **types**, distinguish `ALIAS`, `NOMINAL`, `OPAQUE`, `HOST HANDLE` and
`VALIDATED`. These can overlap. Derive representation visibility from the public
interface, not the presence of a constructor in the source. Require an explicit
invariant and evidence for every public construction path before displaying
`VALIDATED`. A host-issued identity does not imply a current grant.

For example, the authored part of a proposed cost record for `List.find` could be:

```json
{
  "variables": {"n": "input elements", "k": "elements visited"},
  "work": {"worst": "linear", "in": "n"},
  "callback": {"count": "k", "upperBound": "n", "cost": "sum-of-calls"},
  "auxiliarySpace": "constant",
  "outputSpace": "constant",
  "stack": "constant"
}
```

The model excludes argument evaluation and callback-owned resources. Generate
`O(n) + predicate costs` from these fields, not free-form badge text. Reject a
reference to undeclared `m`. Exercise first, last and absent matches with a
recording predicate. A changed traversal order must fail even if the answer is
unchanged. Check growth separately at n, 2n and 4n against a reviewed envelope.

Generate badges from the same fields as the JSON catalog. Reject undefined cost
variables, missing units, contradictions with known native facts and missing
evidence targets. Until inference exists, label effects as reviewed declarations,
not compiler guarantees. A schema cannot prove purity, termination or Big-O.

## Delivery and rejection tests

1. **Offline slice:** render the home page, `Std.List` and `List.find` from a
   frozen fixture in Hiko. Compare HTML and JSON to reviewed goldens. Rebuild
   twice in different directories and compare every output byte. Inject markup,
   unsafe links, duplicate IDs and a truncated page. Each must escape or fail
   as appropriate, leaving the previous site intact.
2. **Compiler-backed pilot:** cover `List`, `Option`, `Result` and `Dict`.
   Compare the exact public sets. Remove one contract, add a stale one, change
   a signature and swap eager and deferred fallback examples. Require targeted
   failures. Report uncovered modules rather than claiming full coverage.
3. **Executable docs:** run examples offline under declared features and policy.
   Compare values or output; require diagnostic class and site for expected
   compiler errors, exact reasons for policy and budget refusals. Separate
   check-only examples from runs. Use injected services, not live credentials.
   Record skipped cases as gaps. Keep cost models separate from [measurements](../measurements/index.md).
4. **Site checks:** verify anchors, versions, search results, local assets,
   accessibility and generated-file drift. Manually test keyboard and screen
   reader use. Ask a new reader to locate `List.find` and predict the callback
   trace without opening source. Test offline relocation and a URL subpath.
5. **Expansion:** enforce complete `Std` coverage before advertising it. Preserve
   the [current generator](../../crates/hiko-docgen/src/main.rs) and existing
   library links until parity and redirects are verified. Publish only after
   separate approval; retain the previous version for rollback.

No new command, hosting configuration, package change or release gate is introduced here.
