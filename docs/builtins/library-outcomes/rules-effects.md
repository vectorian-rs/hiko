# Operational, effect and JSON outcome rules

**Proposal.** Continue the [basic rules](rules.md); all inherit the
[cross-cutting contract](index.md#cross-cutting-contract) and link to [case families](checks.md).

## random

Negative byte count/nonpositive int bound -> InvalidCount/InvalidBound without advancing the input
RNG. A valid call returns the existing immutable next-state pair. Allocation/work limits are terminal;
keep the generator algorithm/output and current modulo behavior, with no new uniformity claim.

## entropy

Like random count validation; OS entropy failure is structured. OOM/admission/quota failure stays
terminal. Seed validity is not an entropy operation; every existing seed byte string remains valid.

## regex

Invalid pattern -> Regex.error with typed syntax cause/offset where available; matching/replacement
success is Ok. No match is Ok false or the original replacement outcome, not an error. Preserve the
existing regex/replacement grammar and limits, including guards; do not classify resource exhaustion
as an invalid pattern or silently return the input on compile failure.

## format

Keep %d/%b/%s/%f and %% and treat a final lone % literally as today. Unknown specifier, wrong item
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
native json_get policy check; this is not an ungated source replacement. Empty path returns
Some root, including JNull. Key uses exact literal names (including dots/empty/numeric strings),
Index uses a nonnegative array index. Missing key/out-of-bounds -> Ok None; wrong container/negative
index -> Err. Present null/empty -> Some corresponding constructor. For manually built duplicate
JObject fields, last matching key wins, matching DOM reparsing of the serializer's duplicate-preserving output.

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

Explicit report output -> Ok overall status or Report.error(Output Stdio.error); do not print an Err.
Preserve summary-then-table order and stop on first write failure; a prefix may already be visible.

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

update_spec becomes a total opaque action-list request builder, not hand-written JSON. Existing
update native operation receives structured actions and executes them in order; no new JSON grant.
Return final issue JSON text. Prevalidate NUL in every action string as InvalidUpdate; other empty
strings remain literal data, subject to provider validation. Ordinary failure is always
UpdateFailed(completed,cause), including zero for preflight and n after n actions if final view fails.
Count only gh-acknowledged successful actions; the failing action may also have applied remotely.
No retry/rollback/idempotency guarantee. Empty actions only perform final view.

## http

Return Result with structured URL/request/transport/UTF-8/decoding errors. Keep an HTTP response,
including non-2xx status, as Ok(status,headers,body); caller chooses status policy. Typed JSON and
JSON-compatible MessagePack decoders return Client.json (the canonical JSON type), not an unconstrained 'a. Binary payload is
bytes. Reject invalid text headers rather than map them to "". Preserve authority/redirect/timeouts,
response/body quotas and existing supported MessagePack subset, without granting JSON peer leaves.
