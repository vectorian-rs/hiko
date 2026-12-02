# Complexity implementation notes

Use the [model and variables](complexity.md) with every catalog cost. This audit follows the
baseline implementations; it is not timing evidence or a promise about an unimplemented bridge.

## Core and numeric

[List](../../../libraries/Std-v0.1.0/modules/List.hml) scans singly linked lists. Map/filter build
reversed accumulators and reverse again; foldr first reverses its input. These stay O(n) plus
callbacks, with temporary list allocation. Append traverses/copies the **first** list and shares
the second. Zip stops at the shorter list. All/any/find short-circuit; negative baseline nth,
take and drop can walk the whole finite input rather than rejecting immediately.

[Option](../../../libraries/Std-v0.1.0/modules/Option.hml),
[Either](../../../libraries/Std-v0.1.0/modules/Either.hml) and most
[Result](../../../libraries/Std-v0.1.0/modules/Result.hml) combinators inspect a fixed number of
constructors, plus executed callbacks. Result.traverse/all/sequence stop at the first Err;
validation traversals visit all elements. Applicative apply copies the left error list when
both inputs are Err; lifts can repeat that copy a fixed number of times. Constant wrapper cost
never means a callback is constant or that precomputed Result arguments were evaluated lazily.

[Numeric primitives](../../../crates/hiko-vm/src/builtins/numeric.rs) operate on fixed-width
values; decimal integer parsing scans input bytes, whereas formatting fixed-width numbers has
bounded output size. O(1) numeric rows do not describe arbitrary-precision arithmetic. Explicit
checked/wrapping/saturating semantics and failure paths remain those in the outcome matrix.

## Strings, bytes and formatting

[String primitives](../../../crates/hiko-vm/src/builtins/string.rs) count Unicode scalars for
length, walking UTF-8. Substring scans from the start to locate scalar boundaries and copies
the selected bytes; it is not O(returned length) for a distant start. Contains/split/replace
include needle search/preprocessing, part construction and output copying. Affix comparisons
inspect at most the shorter string. Join includes list traversal, separators and output bytes.
The bounds use the baseline Rust string search implementation, not a new stable native ABI promise.
[Bytes](../../../crates/hiko-vm/src/builtins/bytes.rs) length/get are indexed constant work;
conversion validates/decodes and copies bytes; slice copies the selected range. Proposed strict
UTF-8 and range checking can retain those bounds but are not implemented here.

[Format](../../../libraries/Std-v0.1.0/modules/Format.hml) repeatedly calls scalar-indexed
substring and concatenates a growing accumulator. Hence format can be quadratic in format input,
and costs O(n·L) for repeated prefix copying when inserted strings dominate output. The argument
count term covers a proposed unused-items check; baseline may ignore unused items. Padding and
column repeatedly recount and copy a growing string: O((w+1)·(n+w)), **not O(n+w)**. Spaces builds
one character at a time recursively and is quadratic. Clip scans input even when its output is
short. Row/lines are joins; row_with_widths sums the per-cell padding/scanning costs.

[Log](../../../libraries/Std-v0.1.0/modules/Log.hml) uses fixed-width arithmetic for timestamp
components and fixed-width level padding; formatting a line copies target/message bytes.
Disabled direct logging returns before clock/format/output work. General Log.pad_right still has
the same repeated-growth problem as Format. Field_parts walks list cells without copying field
text; kv copies the joined output. Emit delegates to a handler, so E includes any selected sink
and formatting, even though the source wrapper is constant work. Handle_with/to_stderr/discard
also run the supplied thunk; discarding events does not make that thunk constant or pure.

## JSON and readers

[Legacy JSON](../../../crates/hiko-vm/src/builtins/json.rs) get/keys/length parse the **entire
text on each call**. Get then walks its path and returns copied/rendered selected data; keys
copies names; string length counts scalars. `J` retains parser, numeric and DOM-map costs rather
than claiming every JSON input parses linearly. The serializer in
[json_value.rs](../../../crates/hiko-vm/src/builtins/json_value.rs) recursively creates subtree
strings and joins them at each parent: O(d·(v+L)), counting repeated shared-value occurrences.
It still rejects excessive nesting; this formula does not remove the 128-level guard.

Proposed parsed-value get/keys/length remove reparsing, but the bridge's shape validation,
representation traversal and result materialization are not yet specified. Their P bound is
**TBD**, not O(1) or a claimed logarithmic lookup. Source JSON objects/arrays use list payloads;
list array indexing is not Rust Vec indexing. Reconcile the actual approved bridge before giving
these proposed operations a stronger bound.

[Reader initialization](../../../crates/hiko-json/src/core.rs) validates UTF-8 and reserves
input-sized scratch, without eagerly parsing the document. It retains shared input but is still
O(n) due to validation. [Owned operations](../../../crates/hiko-json/src/owned.rs) inspect only
the current cursor work: b includes whitespace, skipped members/values and finish-drained suffix.
Find_next_field includes every compared field name and skipped nonmatching value. Numeric reads
include backend conversion work J, not just fixed-width result construction. A repeated peek or
backend validation may inspect bytes again; b is inspected bytes, not an assertion that each byte
is touched once over arbitrary API sequences. VM string/key/read_json_text results are independent
copies: add L in [VM dispatch](../../../crates/hiko-vm/src/vm/json_reader.rs). Close releases the
owner without validating unread JSON; constant algorithmic cleanup excludes allocator/GC costs.
Finish/finish_object/finish_array can drain arbitrarily much unread input, so none is O(1).

## Time, randomness and regex

[Time](../../../libraries/Std-v0.1.0/modules/Time.hml) uses fixed-width arithmetic and wrappers;
clocks and sleep additionally involve the OS/runtime. A long sleep is not constant elapsed time.
[Date](../../../libraries/Std-v0.1.0/modules/Date.hml) wraps serialized strings, not a cached
native calendar object. Timezone_name/to_rfc9557 return stored references; native field getters
reparse through [Jiff](../../../crates/hiko-vm/src/builtins/date.rs). D deliberately leaves that
provider work explicit. Local-zone discovery can perform OS/database work; no timezone database
size or calendar-provider bound has been established by this audit.

[Random](../../../crates/hiko-vm/src/builtins/random.rs) seed walks seed bytes, byte generation
writes requested bytes, and int_between uses a single PCG step and modulo, not an unbounded
rejection loop. Entropy additionally waits on the OS. These costs do not certify randomness quality.
[Regex](../../../crates/hiko-vm/src/builtins/regex.rs) has a 32-entry process-tree cache, with
pattern comparisons on lookup. Misses compile, possibly retrying above the smaller cache limits;
K is not assumed O(pattern bytes), since counted repeats expand. With compiled size m, one search
has the regex engine's O(m·n) bound; repeated replace_all searches can reach O(m·n²), plus template
expansion/output. A cache hit does not eliminate input scanning or mutex/allocator overhead.

## I/O, effects, processes and providers

[Filesystem source functions](../../../libraries/Std-v0.1.0/modules/Filesystem.hml) perform
effects. Their O(1)+E rows are **not** O(1) file access: E includes the selected handler. With
[the standard native provider](../../../crates/hiko-vm/src/builtins/filesystem.rs), reads/writes
copy/validate transferred bytes plus path resolution and X; list_entries enumerates/copies entry
names. Walk sorts each directory before recursion: include the sum of directory sorting comparisons,
path-byte comparison/copying, visited-path hashing/equality, symlink resolution and emitted paths,
plus filesystem I/O. Glob also compiles/matches the pattern; cap-directory and ordinary paths use
different traversal code. No O(matches-only), constant-time permission test or globally linear
recursive glob bound is claimed. A custom run handler may instead do arbitrary work.

[Environment](../../../crates/hiko-vm/src/builtins/env.rs),
[stdio](../../../crates/hiko-vm/src/builtins/stdio.rs) and
[exec](../../../crates/hiko-vm/src/builtins/exec.rs) include name/argument/payload copying and
output/diagnostic capture. Env also depends on host lookup B. Capturing empty output can still
block; subprocess work is not bounded by argument size. Path.join copies its input paths.
Testing.equal follows [values_equal](../../../crates/hiko-vm/src/vm/mod.rs), including repeated
visits through shared subgraphs, not just unique object count. A successful check need not copy
its message; n covers the error-message path. Panic copies its text; exit may trigger cleanup S.

[Fiber](../../../libraries/Std-v0.1.0/modules/Fiber.hml) wrapper scans are separated from S:
spawn/await/cancel are not constant total runtime. Closure/result transfer depends on captured
and returned graphs; waiting depends on child work; failure can cancel/reap other children.
All/any perform linear source-list work; join_all also passes the whole pid list to native runtime
bookkeeping. No O(n) scheduler bound or O(1) join/cancellation latency is certified by these rows.

[HTTP](../../../crates/hiko-vm/src/builtins/http/client.rs) includes argument/header/response
materialization, transport X, runtime S and provider/codec B. request_json parses JSON and builds
a runtime value; request_msgpack decodes MessagePack. Neither is O(response bytes) by fiat.
[Blake3](../../../libraries/Hash-v0.1.0/modules/Blake3.hml) hashes all input bytes into a fixed
size output. [AWS](../../../extensions/hiko-ext-aws/src/lib.rs) handle constructors remain lazy:
profile construction copies the name, client construction shares the handle. Service calls
include row materialization, credential/config/provider work and requests. S3/SQS consume one
SDK response; CloudWatch consumes its paginator's pages. SDK retry work remains in B/X, with
no one-network-attempt or completeness claim added.

[Github](../../../extensions/hiko-ext-github/src/lib.rs) copies request/captured text and invokes
gh; gh/provider work and latency are B/X. Update currently parses JSON then executes a fixed set
of optional actions; proposed ordered actions scale with action count. The source
[join_actions](../../../extensions/hiko-ext-github/src/Issue.hml) repeatedly copies suffix strings:
O(a·(n+1)) worst-case, not linear in final JSON bytes. Proposed opaque update_spec targets O(1)
**only if it shares the existing action list**; validation/copying at construction would change
that target. Update preflight/native capture/schema/admission remain implementation-plan decisions.

### Native extension coverage

The eleven registrations in the [boundary map](boundaries.md) use these baseline costs:

| Native functions | Cost |
|---|---|
| aws_config_sso_profile | O(n) |
| aws_s3_client, aws_sqs_client, aws_cloudwatch_client | O(1) |
| aws_s3_list_buckets, aws_sqs_list_queues, aws_cloudwatch_describe_alarms | O(n+L)+B+S+X |
| github_issue_create, github_issue_view, github_issue_list | O(n+L)+B+X |
| github_issue_update | B: O(n+L)+J+B+X; P: target O(a+n+L)+B+X |

The last row is an unimplemented ordered-action target, not a bound on an approved native ABI.

## Reporting

[Health](../../../libraries/Sre-v0.1.0/modules/Health.hml) overall/count scan checks. Report.ordered
uses four stable filters over a closed status domain, not the old insertion-sort algorithm;
Report.insert itself still scans a sorted prefix. In
[Report](../../../libraries/Sre-v0.1.0/modules/Report.hml), repeat doubles strings: total byte
copying is geometric in final output, plus logarithmic recursion (even for empty repeated text).
Cell/word use a fixed number of fixed-pattern replacements. Table scans/escapes input fields,
finds widths, then constructs **padded output**: O(n+t+L), not O(check count) independent of text.
Report adds predicate calls and output latency. This algorithmic bound does not certify linear GC
work, constant heap, a smaller low-limit success threshold or measured scaling.
CloudWatchAlarms adds row mapping and concatenated display fields to the underlying service costs.

Return to the [outcome index](index.md).
