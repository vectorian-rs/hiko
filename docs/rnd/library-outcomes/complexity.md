# Runtime complexity model

The cost catalogs annotate every baseline function, callable constructor alias and constructor.
These are **source-derived algorithmic costs**, not measured timings, a new runtime guarantee,
or approval of the proposed migration. Baseline remains
`91fe6b13b94f0788b33da4308f72b55d357ae7a1`.
See [implementation notes](complexity-notes.md) for evidence and important non-linear cases.

## Catalogs

These list all **324 functions, 33 constructors and 12 values** (369 entries across 39 sources),
including unchanged exports, aliases and helpers; the outcome matrices remain changed-exports-only.
The other 46 inventory entries are type/datatype/effect declarations, not additional functions.

| Catalog | Modules |
|---|---|
| [Core and numeric](complexity-core.md) | List, Option, Either, Result, numeric modules |
| [Data and I/O](complexity-data.md) | Time, Date, Bytes, String, Env, Stdio, Filesystem, Path, Exec, System, Testing, Random, Regex |
| [JSON and control](complexity-control.md) | Json, JsonReader, Fiber, Format, Log |
| [Services and reporting](complexity-services.md) | Hash, Http, Aws, Github, Sre |

## Reading a cost

- `O(f)` is an upper bound on the operation's algorithmic work under the size model below;
  it is not a tight lower bound or a statement that every input takes that long.
  Read every bound as including constant call overhead, including when a size is zero.
- Costs describe **fully applied calls** with already evaluated arguments. Currying alone
  constructs a closure; passing an eagerly computed value does not defer its computation.
- An unqualified bound describes the **baseline**. For a proposal retaining that algorithm,
  it is an implementation target only, not verified behavior. A changed signature does not
  prove an unchanged algorithm. `B:` and `P:` mark explicit differences. `P: TBD` means no
  defensible bound exists until the bridge implementation is selected and reviewed.
- A removed or source-private function retains its baseline annotation, not a promise that
  its proposed replacement is callable or has the same cost. `— declaration` has no call cost;
  `O(1) access` reads a preinitialized value, excluding module initialization.
- Constructor application stores payload references in a fixed-size wrapper: it does not
  recursively copy the payload. This includes Json's callable constructor aliases.
- Use fixed-width machine integers/floats, immutable shared strings/bytes and ordinary list
  cells. Count actual byte copying and scalar traversal, not just source-level call counts.
  Do not treat finite quotas, the 1e9 guards or depth limits as making every operation O(1).

## Sizes

The operation determines the input kind; sizes are nonnegative. Sums cover only work actually
performed before return or failure, unless a row explicitly gives a worst-case full-input bound.

| Symbol | Meaning |
|---|---|
| `n`, `n₁`, `n₂` | Input bytes for text/bytes/native payloads; input element counts for list, Fiber and Health operations; requested byte count for Random.entropy/bytes. For mixed service/reporting operations, `n` counts rows/actions and input bytes as applicable. |
| `L` | Total bytes/elements materialized as output, including captured diagnostic text on an error path. Repeated intermediate copying is counted separately where necessary. |
| `k` | Visited list prefix, including a tested/failing element; at most the list length. Nonnegative nth visits at most index+1 elements; take/drop at most count elements. Baseline negative counts/index can traverse the entire finite list (or fail arithmetic checks). |
| `b` | Bytes inspected by this substring/reader call, including leading bytes/whitespace, skipped values and validation; not necessarily bytes returned or newly advanced. |
| `m` | String needle/affix bytes, except for regex where it is compiled expression size, including counted-repeat/Unicode expansion. |
| `p` | Part count for join/split/rows; pattern bytes for regex. |
| `a` | Format argument count, exec argument/header count, or Github action count. |
| `e` | Total cells in the input error lists for applicative Result combination; a fixed number of lifts can copy an earlier list again. |
| `w`, `wᵢ` | Nonnegative requested padding/repetition width/count; zero for negative requests when the baseline returns immediately. |
| `nᵢ` | Bytes in one formatted cell. The sum in row_with_widths covers cells, including surplus cells without a width. |
| `t` | Total bytes of reporting input fields/source. |
| `v` | Value occurrences/bytes visited by equality or JSON serialization. Shared subgraphs may be visited repeatedly; this is not unique heap-object count. |
| `d` | JSON container depth plus one; repeated subtree string construction is charged at each enclosing level. |
| `h`, `r` | Regex match count and replacement-template bytes. |
| `q` | Sum of field-name comparison work during find_next_field, including repeated comparisons with the requested name. |

## Composed and unresolved costs

These terms are **additive work**, not constants. A formula containing one is deliberately not
claiming a polynomial bound in input bytes alone. Unknown provider complexity is a documented
limitation, not hidden behind an O(1) wrapper.

| Term | Meaning |
|---|---|
| `C` | Work of callbacks actually invoked, including dynamically supplied sinks/thunks. Zero for a branch that invokes none. A callback may not terminate. |
| `E` | Effect handler search/capture/resumption and selected handler/provider execution. Includes native filesystem work when Filesystem.run handles an operation. Custom handlers can do arbitrary work. |
| `S` | Scheduler/process bookkeeping, closure/result transfer, waits, cancellation, cleanup and child execution needed for completion. This is not O(number of public wrapper calls). |
| `X` | External OS, entropy, clock, filesystem, network, process or stream latency. No input-size-only wall-clock upper bound is asserted; waiting can dominate or fail. |
| `B` | Provider/codec CPU work not bounded by this source audit: SDK/config/credential loading, HTTP/MessagePack encoding/decoding, gh and host environment lookup. Includes repeated requests/retries where the existing provider performs them. |
| `D` | Jiff timezone/database lookup (including provider I/O), date parsing/formatting and calendar work. In particular date field access reparses the string-backed date; D is not assumed constant. |
| `J` | JSON backend parsing/validation/numeric conversion and DOM map construction, when used. DOM object insertion/comparison and long numeric tokens are not certified linear here. Reader calls charge only their backend work, not an invented full DOM parse. |
| `Q` | Baseline JSON query/path traversal, map lookup, scalar counting or key enumeration after parsing. Zero for a length/keys branch with no applicable traversal. |
| `K` | Regex cache-miss compilation, including fallback compilation above the smaller cache limits; zero on a hit. The bounded cache lookup still compares pattern text. |

For total observed runtime, also add **GC, allocation/admission, policy checks and runtime
bookkeeping costs** not assigned a bound here. They depend on live heap/control state, process
count, configured authority and the allocator, not solely the function's explicit arguments.
No O(1) row certifies constant end-to-end latency or constant heap. Terms can overlap (for example,
a callback performs an effect); they are conservative composition terms, not accounting credits.
No formula supplies fuel/host-work calibration, RSS, live-service or independent acceptance evidence.

## Proposed-only functions

Option.or_else and Option.unwrap_or_else shipped in #279 and are in the [Std.Option catalog](complexity-core.md#stdoption).
New fixed-arity error/path/status constructors target O(1) reference wrapping;
constructing their strings/lists beforehand is not free. These are future implementation targets.
All eleven registered native extension functions are covered in the [provider notes](complexity-notes.md).
Return to the [outcome index](index.md).
