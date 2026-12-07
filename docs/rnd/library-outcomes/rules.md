# Outcome rules

Part of the [#272 proposal](index.md). Matrix rows select one rule and a [case family](checks.md).
Every rule inherits the [cross-cutting contract](index.md#cross-cutting-contract).
`error` names below belong to the owning module; [boundaries](boundaries.md) defines the cases.

## keep

Keep the existing total computation, type/constructor, explicit output-free helper or explicitly
fail-fast boundary. Total is relative to correctly typed input and existing terminal limits, not
unlimited memory or infallible user callbacks. System.exit/panic, Testing.check/equal/fail and
Fiber.join_or_fail deliberately stop/fail; do not convert them into recoverable errors.
List.zip deliberately stops at the shorter input. Format clip/column use empty output for width <=0;
padding leaves sufficiently wide input unchanged. Random.seed accepts **all** byte strings, even
empty, and is deterministic; do not invent seed validation or improve its distribution in this task.
Float sqrt/abs and Float32 arithmetic retain IEEE NaN/infinity/rounding behavior.

## existing

Keep the existing Option/Result/Either branching and pure aliases. map/and_then/or_else invoke only
the selected callback. Result.traverse stops at first Err; validation traversals collect errors in
input order. Result.fanout/validate_fanout call both functions because their arguments are eager;
map2/both/apply cannot prevent evaluation that already happened. with_default/get_or/unwrap_or and
Either.from_left/from_right take eager **values**. New Option fallback callbacks are lazy.

## tap

Narrow tee/tee_err callbacks to `unit` as their comments intend. Current inferred callbacks can
return anything, including an ignored Err. Fallible side effects should use and_then/map_err with
explicit handling, not an unchecked tap. Preserve the original Result and branch-call count.

## private

Make this currently public implementation helper/constructor source-private, or delete it if its
old bridge disappears. Test negative access from another source and positive internal callers.
Do not infer privacy from a spelling such as FiberInternal. No public unchecked constructor alias.

## sealed

Keep a nominal abstract Date.date/Date.timezone/Time.duration, with representation constructors
hidden. Only documented checked constructors introduce validated values; imported signatures and
native adapters must preserve identity. Time.instant/monotonic integer constructors remain as
listed; this proposal does not claim those represent only genuine clock readings.

## lookup

find returns first Some, or None; never calls its predicate again after a match. last [] is None.
nth becomes index-then-list (data-last), an explicit breaking change from today's list-then-index
order, following #272 rev1's recommendation. Negative indices (including the minimum int) return
None **before traversal or subtraction**; an index beyond the end is None. None is not Err and no
panic alias remains.

## count

Negative take/drop count is Err(InvalidCount count) before traversal. Nonnegative counts retain
prefix/suffix semantics: oversize take returns the available input; oversize drop returns [].
These are deliberate count semantics, unlike a strict range request. Preserve bounded-stack order.

## utf8

Bytes.to_string becomes strict: valid UTF-8 -> Ok text, invalid -> Err(InvalidUtf8 byte_offset).
Since #294 invalid input is a runtime error, not replacement text. No silent replacement or lossy compatibility API is added here.

## byte-lookup

Bytes.get is a safe single-element lookup: negative/out-of-range -> None; valid -> Some byte value
0..255. Preserve existing native byte-access policy/work checks even on absence; do not implement an
ungated source shortcut. Like List.nth, no ordinary data failure needs an extra Result layer.

## range

Negative/out-of-range substring and slice -> Err(InvalidRange). Slice no longer clamps silently.
Allow zero length at the end. Validate `start <= size` and `length <= size-start` without overflow;
never form `start+length` before checking. Bytes use byte positions; String.substring retains
Unicode scalar positions. Bounds refusals are data errors; allocation/work refusals remain terminal.

## parse-number

Preserve native decimal parsing grammar, including current Unicode trimming and optional plus sign;
classify syntax versus out-of-range from the typed parse error. No guessing from its Display text.
Signed/unsigned ranges remain i64/u64. Empty or malformed text is Err, not absence or zero.

## convert

Int.abs(min) -> Overflow; negative Word.of_int/too-large Word.to_int -> OutOfRange; Char.of_int
rejects negative, surrogate and >U+10FFFF values with InvalidScalar. Successful conversion is exact.
Char.to_int and formatting retain total signatures.

## numeric-alias

Remove checked_of_*/checked_add Option alternatives; use the canonical conversion/arithmetic Result.
Do not keep a second overflow-as-absence convention. This is an explicit breaking proposal.

## checked-number

Checked narrowing, add/sub/mul/neg return OutOfRange or Overflow rather than trap. Keep integer
widths, operand order and min/max constants. Explicit wrapping/saturating names retain total
semantics. Word32.to_int remains total: every u32 fits an i64.

## divide

Division/remainder by zero -> DivisionByZero. Signed min / -1 and min rem -1 retain the underlying
checked-operation overflow policy, now Err(Overflow). Do not replace them with core-operator
changes.

## float-int

Float.ceil/floor return integer results today, using Rust's saturating float-to-int cast (NaN -> 0).
Propose Err(NonFinite) for NaN/infinity and Err(OutOfRange) if the **rounded** value is not in i64.
Check the exclusive f64 upper boundary 2^63; do not compare to a rounded `i64::MAX as f64`
inclusively. Float32.of_float still rounds to IEEE f32; it is not an integer checked conversion.

## env

Unset -> Ok None; present empty -> Ok(Some ""); invalid Unicode -> Err(InvalidUnicode).
After existing native capability/variable policy checks, reject an empty name, NUL or '=' as
InvalidName before lookup; do not misclassify std::env's NotPresent for invalid names as absence.
Other Unicode/punctuation in a valid name remains permitted. Capture VarError before erasure;
capability/variable allowlist denial stays terminal.

## stdin

read_line: EOF -> Ok None; blank LF line -> Ok(Some ""); remove one terminal LF, retaining a
preceding CR as today. read_stdin returns all text, including Ok "" at EOF, without trimming.
Invalid UTF-8 and host read errors are structured; byte/work/resource quotas remain terminal and
unreimbursed.

## stdio

Output is intentional: Ok () or structured host write/flush error, never implicit printing of an
Err. Implement consistent stack/register/threaded backend delivery; placeholder builtin stubs are
not the actual output contract. A failed output can already have written a prefix; do not retry
automatically.

## filesystem

Operations return Result, including predicates. Nonexistence is Ok false for exists/is_directory/
is_regular_file; proven operational metadata failures are Err, not false. For required reads/
removes/listings, nonexistence is Err(Io(NotFound, code)). Predicates follow symlinks; a dangling
link is Ok false. For multiple allowed candidates, preserve lookup order/short-circuit true; false
requires all candidates proved negative, otherwise return the first operational failure. Encountered
policy/sandbox denial, including ambiguous PermissionDenied provenance, remains terminal. Native
listings/glob/walk must not replacement-decode OS paths: unrepresentable names ->
InvalidPathEncoding. Preserve raw-path authorization, symlink/cycle and traversal order semantics
before string conversion; partial failure is Err, not partial Ok. A failed write/remove may already
have changed state; no rollback/atomicity/durability promise or implicit retry. All Hiko
policy/root/quotas stay terminal.

## fs-effect

Keep the effect's payload and identity; its resume value becomes the corresponding Result. Public
wrappers, local user providers, default Filesystem.run, metadata and both VMs must agree. run keeps
`(unit -> 'a) -> 'a`: it does not implicitly unwrap/propagate an Err returned by the callback.

## exec

Successful execution returns Ok(status, stdout, stderr), including nonzero exit; use Exited code or
Signalled optional_signal, not -1. Empty command/NUL in command or arguments -> InvalidArguments
after the existing native availability check, before executable resolution.
Resolution/authorization/ fingerprint failure stays terminal, not Spawn. After authorization, OS
spawn failure -> Spawn, pipe/wait failure -> Io, invalid decoded stream -> InvalidUtf8. Preserve
exact text, allowlists, identity, per-stream limits, byte charging and kill/reap behavior.
Configured exec deadline, cancellation and quota refusals stay terminal. No shell, retry, widening
or replacement decoding.

## date-parse

Supplied invalid date text -> InvalidSyntax; named zone lookup failure -> TimezoneUnavailable,
not None. Retain supported RFC/zone grammar and canonical representations. fixed_offset accepts
-1559..1559 minutes inclusive (jiff's existing +/-25:59 bound); outside -> InvalidOffset. Construct
sealed values only after successful validation. Do not classify opaque zone errors by their text.

## date-op

Operations with native clock/database/range/format failure return Date.error. Invalid format or
unrepresentable instant is Err; unavailable clock/zone discovery is operational Err. Do not invent
IO-vs-unknown-name detail absent from jiff's public error API. Pure stored-text getters and UTC
constant retain their signatures. Field getters (year..weekday) stay total: a sealed date is
already validated. Never unwrap a validation Result internally.

## local-zone

Return a discovered zone or Err TimezoneUnavailable, not None or fabricated UTC. Today jiff falls
back to `Etc/Unknown`, which Hiko rejects, so the caller gets None without a reason. The existing
jiff error API does not provide a reliable public absent-vs-IO discriminator; do not infer one from
messages. A future provider proving ordinary absence would require a separately reviewed contract
change.

## time-checked

Negative durations -> NegativeDuration; from_s validates before multiplication. Checked shift/add
and duration construction return Overflow when unrepresentable. Sealing Dur prevents invalid values
from bypassing these constructors. of_epoch_ms accepts every i64 millisecond value, unchanged.

## time-option

Backward diff/elapsed or duration subtraction below zero -> Ok None **before subtraction**.
A nonnegative mathematical difference exceeding i64 -> Err Overflow; otherwise Ok(Some duration).
Use argument order as documented: diff(later, earlier), elapsed(earlier, later).

## clock

Epoch clock failure/unrepresentable milliseconds -> Time.error; no zero/default epoch. Do not turn
current-process resource failure into a clock error. monotonic_now retains its existing total clock
counter contract; no new unit, precision, calendar or epoch representation is introduced.

## sleep

Successful completion -> Ok (); ordinary host timer failure -> Time.error. Process cancellation,
quota refusal and scheduler/runtime shutdown remain terminal; do not report them as a successful
sleep or retry. Negative duration is excluded by checked construction, not silently clamped.

## random

Negative byte count/nonpositive int bound -> InvalidCount/InvalidBound without advancing the input
RNG. A valid call returns the existing immutable next-state pair. Allocation/work limits are
terminal; keep the generator algorithm/output and current modulo behavior, with no new uniformity
claim.

## entropy

Like random count validation; OS entropy failure is structured. OOM/admission/quota failure stays
terminal. Seed validity is not an entropy operation; every existing seed byte string remains valid.

## regex

Invalid pattern -> Regex.error with typed syntax cause/offset where available; matching/replacement
success is Ok. No match is Ok false or the original replacement outcome, not an error. Preserve the
existing regex/replacement grammar and limits, including guards; do not classify resource exhaustion
as an invalid pattern or silently return the input on compile failure.

## format

Keep %d/%b/%s/%f and %%. A final lone % becomes UnknownSpecifier, a deliberate change from
today's literal %. Unknown specifier, wrong item
kind, missing item and excess items -> distinct Format.error, not placeholder text or ignored items.
Native substring/formatting work remains charged; helpers become private.

## widths

Require one width per cell: mismatch -> WidthCountMismatch. Nonpositive widths still produce empty
cells; positive widths use existing clipping/padding semantics, Unicode positions and ordering.
Other documented Format width helpers keep their deliberate boundary behavior.

## log-level

Case-fold/trim as today, then return Ok level or Err InvalidLevel. Parsing an invalid supplied value
is validation, not absence. No default level is chosen by the parser.

## log-env

Remove the implicit default argument. Missing variable -> Ok None; valid -> Ok(Some level);
invalid Unicode/invalid configured level -> Log.error preserving the cause. Callers select defaults.

## log-format

format_line remains public but checked: timestamp outside its supported RFC3339 year range (0..9999)
-> InvalidTimestamp; support negative epoch milliseconds using floor division. No clock read/output.
Helpers become private; avoid a Date feature/permission requirement for ordinary logging.

## log-output

Filtered event -> Ok () without clock or output work. Enabled event -> clock/format/write success
or Log.error containing that structured cause. Preserve explicit logger threshold/target behavior.

## log-event

LogEvent providers resume with R<unit,Log.error>; emit returns that value. No automatic propagation
through the enclosing function and no swallowing the sink's Err. Payload/handler identity stays put.

## log-handler

handle_with's sink returns R<unit,Log.error>; to_stderr adapts Stdio errors explicitly. A handler
preserves f's result type and resumes the emit call with the sink outcome. No wrapping f's unrelated
value/error into another Result and no intercepting terminal VM errors.

## log-discard

The explicitly chosen discard handler performs no output/clock work and resumes each event with
Ok (). This is caller-selected suppression, not suppression of a host failure that already occurred.

## fiber-error

Public Fiber.error wraps Child(Fiber.child_error), InvalidCount count or EmptyInput. Reexport the
five child-error constructors so callers can inspect it without protected imports. Preserve native
child tags/payloads/meaning and rendering; new source-level cases do not recode runtime ABI.

## fiber

join/joins/both/first/any preserve child failure, cancellation, ownership/reaping and ordering.
all rejects >10000 entries with InvalidCount **before spawning**; [] -> Ok []. any [] -> EmptyInput.
Do not add that bulk cap to any/first or recover current-process budget/cancellation failures.

## json-parse

Full-document parse -> Ok Json.json or InvalidSyntax(line,column), including parser numeric-range
refusal; no partial/suffix success or Display-based error classification. Keep existing DOM number,
duplicate-key and UTF-8 policies, distinct from the reader's source-copy
contract. Current resource/nesting guards remain terminal, not normal malformed-input recovery.

## json-write

Typed JSON serialization -> Ok string or structured invalid value (for example nonfinite JFloat).
No fallback to null/empty/stringified arbitrary Hiko values. Existing depth/work/allocation limits
remain terminal. This does not turn read_json_text into a serializer.

## json-get

Accept typed path parts and a parsed value, not dotted text or repeated parsing. Keep the existing
native json_get policy check; this is not an ungated source replacement. Empty path returns Some
root, including JNull. Key uses exact literal names (including dots/empty/numeric strings), Index
uses a nonnegative array index. Missing key/out-of-bounds -> Ok None; wrong container/negative index
-> Err. Present null/empty -> Some corresponding constructor. For manually built duplicate JObject
fields, last matching key wins, matching DOM reparsing of the serializer's duplicate-preserving
output.

## json-keys

Object -> Ok keys; nonobject -> WrongKind, not []. Keep native json_keys policy checks on runtime
values, not reparsed text. Preserve member order of the parsed representation (including supplied
JObject order/duplicates); parsing retains its existing duplicate-key policy.

## json-length

Array/object -> element/member count; string -> UTF-8 byte length (existing Json.length convention,
not String.length's scalar count); other kinds -> WrongKind, not zero. Keep native json_length
policy checks on runtime values. Never reparse stored JSON.

## reader

Return Result for syntax/wrong-kind/range/token/state/closed-cursor errors, retaining absolute byte
offsets and exact read semantics. Field/end absence is a successful None/false. Wrong-kind/parse/
state failure still invalidates the shared cursor; aliases cannot resume or resurrect it. Selected
reads do not validate the suffix; finish does. Resource/GC/host-work/owner-admission failures stay
terminal and still clean up before refund; error-value allocation is itself admitted.

## reader-start

of_string retains its total-within-limits handle construction: it does not parse/validate the whole
input, so malformed content is detected on subsequent use. Input/admission/slot limits are terminal,
not Err. Rooted ownership, pin, protected identity and send rejection remain unchanged.

## reader-close

close remains idempotent unit, discarding without validation. No ordinary IO failure exists for this
in-memory owner. Terminal failures are not converted into Ok; invalid forged native handles are
invariants, not a supported Result recovery path. Keep close cleanup on spent-work failures.

## health

Preserve Health.status mapping/urgency and overall [] = Healthy. Keep optional transition timestamp
as O<string> through Health.check. CloudWatch unknown state maps deliberately to Health.Unknown;
it is not a fabricated success for a failed service request.

## report-table

Render absent `since` as the documented empty table cell, at the display boundary only. Keep stable
urgency ordering, cell escaping, summary counts and table format. No general sorting API is added.

## report-output

Explicit report output -> Ok overall status or Report.error(Output Stdio.error); do not print an
Err. Preserve summary-then-table order and stop on first write failure; a prefix may already be
visible.

## service

AWS/Sre calls return their module-owned structured error; Sre.checks retains CloudWatch.error.
Keep lazy SSO config/client initialization, profile/service permissions, pagination behavior and
resource accounting. Missing required response name/state -> InvalidResponse; do not fabricate a
valid model. No live calls, new providers/endpoints, retry scheme or account-completeness claim.

## service-fields

S3 optional creation date/ARN and CloudWatch optional transition date/reason stay Option from the
SDK. Present-empty is Some "", never None. Required missing/empty name and missing state fail the
service boundary; unknown present state remains data. No date parsing, create-only bucket-name
validation or nominal domain/record migration yet. Getter signatures narrow to their model aliases.

## github-result

Remove Issue.result/Ok/Err and use imported Std.Result constructors. No second result family or
string alias pretending to be a structured error; migrate all callers and extension requirements.

## github

Typed spawn/IO/nonzero-exit/invalid-response causes become Issue.error; retain exit code/signal
where available. Repo denial stays terminal. Do not scrape stderr for authentication/status meaning,
print it automatically, trim meaningful response data or echo request bodies in error messages.
list_open remains explicitly limited to 100, not an exhaustive pagination API.

## github-update

update_spec becomes a total opaque action-list request builder, not hand-written JSON. Deliberate
change: today one batched `gh issue edit` runs, then close, then reopen, and duplicate keys are
rejected. The native update operation receives structured actions and runs one gh call per action,
in order; no new JSON grant. Return final issue JSON text. Prevalidate NUL in every action string as
InvalidUpdate; other empty strings remain literal data, subject to provider validation. Ordinary
failure is always UpdateFailed(completed,cause), including zero for preflight and n after n actions
if final view fails. Count only gh-acknowledged successful actions; the failing action may also have
applied remotely. No retry/rollback/idempotency guarantee. Empty actions only perform final view.

## http

Return Result with structured URL/request/transport/UTF-8/decoding errors. Keep an HTTP response,
including non-2xx status, as Ok(status,headers,body); caller chooses status policy. Typed JSON and
JSON-compatible MessagePack decoders return Client.json (the canonical JSON type), not an
unconstrained 'a. Binary payload is bytes. Reject invalid text headers rather than map them to "".
Preserve authority/redirect/timeouts, response/body quotas and existing supported MessagePack
subset, without granting JSON peer leaves.
