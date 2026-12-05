# Contract checks

Part of the [#272 proposal](index.md). Each matrix row names a case family below. These specify
tests for the #272 implementation. #279 added tests for the List, Option and Result slice;
the other checks have not run against the proposed API.

## T

For every retained pure value/constructor/type, compile the listed signature and one concrete
construction/use; apply parametrically polymorphic functions to int/string fixtures. Assert
constructor pattern round trips and opaque type mixing rejection, not equality on non-equality ADTs.

- List.map/filter/foldl callback trace is left-to-right; foldr right-to-left. append/reverse/length,
  empty input and unequal zip lengths match their explicit contract.
- Option/Either/Result maps call only the selected branch. is_some/is_none/is_left/is_right and
  is_ok/is_err inspect both variants. Test eager fallback values independently of lazy callbacks.
- For each Result combination/validation alias, compare with its canonical operation on Ok/Err
  products. traverse visits [1,2] and stops at Err 2; validate_traverse also visits 3 and preserves
  error order. fanout invokes both functions; neither promises lazy argument evaluation.
- tee/tee_err accept unit callbacks and skip the other branch; a Result-returning callback rejects
  statically. ignore is an explicit caller-selected discard.
- String literal/Unicode/empty cases cover each retained string operation; substring is family B.
  Char.to_int round-trips valid scalars; integer formatting round-trips validated parsing.
- Float/Float32 IEEE cases include NaN, infinities, signed zero and f32 rounding. Explicit wrapping/
  saturation use extrema. Path.join covers empty/relative/absolute components without host access.
- Blake3.hash covers empty/nonempty known BLAKE3 vectors. Random.seed covers empty/arbitrary bytes
  and deterministic repeated state. No improved uniformity/cryptographic generator claim.
- System.exit runs only in a subprocess with expected exit status. System.panic/Testing failure and
  Fiber.join_or_fail are explicit-failure tests, not Result success tests. Testing.equal exercises
  the existing supported values; this proposal adds no equality rule.

## P

From an importer, every private/removed row rejects name lookup; the documented replacement
compiles. Remaining own-source helper calls still work. Reject Date.Dt/Tz, Time.Dur and hidden
primitive representation coercions; validate boundary/round-trip constructors and distinct
same-spelling imported types. Opaque ascriptions must retain public schemes without leaking hidden
constructors/native ownership.

The baseline compiler accepts this companion-error pattern and rejects assigning an int directly
as Number.t (compile-only proof, not a #272 runtime test):

```sml
import Std.Result
structure NumberError = struct datatype error = OutOfRange | Overflow end
signature NUMBER = sig
  type t
  val from_int : int -> (t, NumberError.error) Result.result
end
structure Number :> NUMBER = struct
  type t = int
  fun from_int n = if n = 0 then Result.Err NumberError.OutOfRange else Result.Ok n
end
val selected = case Number.from_int 0 of Result.Err NumberError.OutOfRange => true | _ => false
```

A source-local datatype inside a structure with exported type alias/functions also typechecks;
its private constructor and representation coercion reject. This is a candidate mechanism for
Date/duration sealing without a nested structure or new syntax. Neither check certifies imported
codegen/ABI behavior: test those at implementation. Current `sig` datatype specs, uppercase `val`
specs, nested structures and source `abstype` syntax are **not** supported escape hatches.

## L

find p [1,2,3] with p matching 2 -> Some 2 and trace [1,2]; no-match/empty -> None. last [] -> None;
last [1,2] -> Some 2. nth 0 [7] -> Some 7; nth 1 [7], nth ~1 [7] and nth of the minimum int -> None.
Use an untimed work counter/control to show negative nth does not traverse or subtract. Negative
take/drop, including the minimum int, -> InvalidCount before traversal. Zero and oversize inputs
exercise deliberate prefix/suffix semantics. No old panic aliases remain.

## B

Bytes.to_string of [0xff] -> InvalidUtf8 at 0, not replacement text. Empty/valid UTF-8 round-trip
through of_string. get first/last -> Some byte; absent/negative/huge -> None, with native policy
checks retained. slice/substring zero-at-end,
negative start/length, too-long request, start beyond end and i64 extremes. No checked sum overflow.
Use `"éx"`: scalar substring 0 1 -> `"é"`; byte indexing/slicing use encoded bytes and can create
invalid UTF-8 bytes, diagnosed only by checked decoding. Slice must not silently clamp.

## N

Use signed min/max, unsigned max, i32/u32 boundaries and one outside each supported conversion.
Parse decimal trimmed `" +12 "`, empty text, malformed digits, a negative unsigned value and range
limits; syntax/range variants follow the typed parser. Char: -1, U+D800, U+110000 reject; U+10FFFF
succeeds. Int.abs(min) -> Overflow. For each checked arithmetic op compare with widened independent
integer arithmetic, including div/rem zero and signed min/-1. Removed checked_* names reject.
Ceil/floor test finite fractional values, NaN/infinity, -2^63 and exclusive upper bound 2^63;
no saturating success or NaN -> 0. Core operators and IEEE f32 operations remain separate controls.

## E

Subprocess-controlled environment: absent -> Ok None; empty -> Ok(Some ""); ordinary text preserved.
With an admitted lookup, empty/NUL/'=' names -> InvalidName, not None; valid Unicode/punctuation
names still work. On Unix, inject a non-Unicode value -> InvalidUnicode; use platform-appropriate
classification on other targets. Disallowed variable/leaf -> terminal denial, never Err
InvalidUnicode or None. Do not use the developer's real environment as fixture data.

## S

Mock stdin EOF versus LF blank line versus `"x\r\n"` (returns Some `"x\r"`), multiple lines, UTF-8
and injected IO failures. read_stdin empty -> Ok ""; no trimming. Mock each of four output functions
with successful/partial/failing writes and flushes, asserting ordered bytes and typed errors.
All variants retain byte charging and terminal quota failure; compare stack/register/threaded paths.

## F

Temporary filesystem/backend fixtures cover every operation/effect and Filesystem.run: successful
read/write/list/remove/create/glob/walk, missing required file -> NotFound, absent predicates ->
false, proven OS access failure -> typed IO error, ambiguous sandbox PermissionDenied -> terminal,
invalid UTF-8 -> offset, invalid glob -> InvalidPattern. Unix non-UTF-8 filenames
(platform-equivalent elsewhere) -> InvalidPathEncoding, not lossy output; raw-path root/symlink
authorization stays intact, including cycles. Enumeration fails as a whole. Predicates follow links:
dangling link -> false; proven OS metadata failure -> Err, not false. Multiple-candidate
positive/negative/operational-error fixtures freeze order and error precedence. Root-policy
denial/symlink escape remains terminal. A custom provider resumes with the correct Result without an
implicit unwrap. No race-proof confinement claim. Native work/roots/quotas remain intact.

## X

Mock child exit 0 and exit 7 are both Ok(Exited code, exact stdout, exact stderr); signal
termination uses Signalled. Injected OS spawn failure after authorization -> Spawn;
unresolved/changed executable stays terminal. Empty command or NUL in command/arguments ->
InvalidArguments after availability check; empty ordinary argument remains valid. Invalid UTF-8
identifies stream/offset. Inject pipe/wait IO errors independently of terminal deadlines. Retain
executable identity policy, per-stream and aggregate I/O bounds, cleanup and failure order. Never
put test secrets in arguments or use arbitrary developer commands; do not test System.exit
in-process.

## D

Time negative/from_s overflow/add/shift boundaries and difference ordering use independent widened
arithmetic. Earlier/later reversed -> Ok None before subtraction; valid nonnegative difference too
large -> Overflow. Date supplied malformed RFC/zone/offset/format -> the named variant; known fixed
zones and canonical text round-trip. Sealed getters cannot be fed forged invalid strings.
Local-zone discovery/lookup failure is TimezoneUnavailable; never infer absence or fall back to UTC.
Test fixed offsets +/-1559 and +/-1560 minutes. Inject clock/timer errors and distinguish
cancellation. Test Log's negative epoch rounding separately (H).
No sleep-based scheduling/timing calibration fixture or precision/domain-proof claim.

## G

Every Random count/bound method: negative count/nonpositive bound -> named Err without consuming
state; zero bytes and valid requests retain original deterministic output/next-state behavior.
Entropy backend error -> EntropyUnavailable, memory refusal terminal. Seed is family T, not invalid.
Regex malformed/valid/no-match/replacement fixtures cover both operations and exact existing syntax;
work/size guard refusals remain terminal and are not mislabeled invalid patterns.

## V

Format.format covers every specifier, %%, final lone %, unknown specifier, mismatched item type,
missing and excess items. UnknownSpecifier uses the percent's scalar offset (including trailing %);
`"é%x"` reports 1, and unknown specifier wins over missing item. ExtraItems gives the unused count.
No `<format-mismatch>`/`<missing-format-item>` fallback. Each width helper checks nonpositive,
narrow, equal and wide inputs, including Unicode. row_with_widths rejects unequal counts; valid rows
preserve order/clipping. Rendering itself does not write or invent recovery.

## H

Every level/parser/logger/emitter alias gets an enabled and disabled branch fixture. Invalid text
-> InvalidLevel; missing env -> None versus empty/invalid value -> Err; caller selects defaults.
Disabled logger touches neither clock nor sink. Enabled log propagates injected clock/write errors.
format_line(-1,...) formats 1969-12-31T23:59:59Z; out-of-range year -> InvalidTimestamp.
Custom LogEvent providers resume with Ok/Err; handle_with/to_stderr preserve f's return and do not
hide the sink error from emit. discard explicitly returns Ok () and never invokes a sink. Test
current-process terminal failures separately; no Date permission is silently added for logging.

## C

Existing deterministic runtime handshake/backend tests, not sleeps: join succeeds/child runtime
failure/cancel/fuel/heap/already-joined variants retain their identity inside Child. join_all
preserves ordering and cancels/reaps on failure; both/first/any preserve ownership and cleanup
semantics. all 10001 -> InvalidCount with zero spawns; all [] -> Ok []; any [] -> EmptyInput. Keep
10000 cap, no new cap on any/first. Current-process budget failure remains terminal. Child error
encodings and canonical Option/native handles remain unchanged; test minimal/default/register
feature profiles.

## J

- parse malformed/full valid JSON; get [] JNull -> Some JNull; missing key -> None; present empty,
  null, array and object remain distinct. Key `"a.b"`, `"0"`, `""` are literal; Index 0 is
  array-only. Negative Index/wrong container -> Err; out-of-range -> None. Manual duplicate JObject
  uses last matching value. Empty parsed object/array versus scalar keys/length cover WrongKind
  rather than []/0. `"é"` has Json.length 2 UTF-8 bytes. No repeated text parsing for parsed-value
  access. Denied json_get/json_keys/json_length leaves stay terminal even for a manually built
  value.
- Each JSON constructor and serializer handles its legitimate payload; nonfinite JFloat rejects.
  Preserve DOM duplicate/numeric policies; selected source copying is not DOM serialization.
- Each reader operation uses a fixture of the required kind plus wrong-kind/consumed/unconsumed/
  closed state. Integer-token-required, numeric range/nonfinite/underflow and malformed text yield
  typed reason/absolute offset. Cursor end is successful None/false; close is idempotent unit.
- of_string accepts malformed text within limits without certifying it. Selected read_json_text
  preserves escapes/numbers/duplicates exactly; a bad unread suffix fails only when reached/finish.
  Err invalidates all aliases; an Err is not a recovery cursor. Preserve independent-copy lifetime.
- Exhaust work/object/bytes/slots and inject output/GC failure: terminal stop, owner cleanup before
  refund and no double release. Err creation itself is admitted/rooted. Sending readers still fails.

## M

Every Health helper and Sre adapter covers all statuses, [] overall Healthy, unknown service state
and optional timestamp Some "" versus None. Report escaping/count/order results match existing
fixtures. Only table display renders absent since as empty; source data retains Option. For each
report/output function inject failure at summary and later table line: stop with Output cause,
retain visible prefix, no implicit error line or retry. Service failure stays Err, not
Health.Unknown.

## A

Mock SDK/SSO/gh runners only; never load real credentials or mutate remote state. Every service call
covers typed configuration/transport/service/response failures; each metadata getter covers required
and optional data. Missing versus empty optional date/ARN/reason remain distinct; missing/empty
required name/state/queue URL rejects. CloudWatch retains page order, transition/updated preference
and whole-second time formatting; S3/SQS remain one-response operations. Profiles/services/repos
denied at native boundaries remain terminal. Github uses Std.Result, rejects old result
constructors, preserves process code/signal, and never classifies auth from stderr. Structured
update fixtures include quotes, backslashes, controls, Unicode, duplicate actions, close/reopen
order, leading flags, empty actions, NUL preflight rejection, empty literal strings, partial failure
and final-view failure; assert completed action count, exact argument arrays and no automatic retry.
list_open keeps 100 and S3's existing one-response behavior; neither test proves exhaustive listing.

## U

Mock every HTTP variant with 200/404/500 responses (all successful transport statuses remain Ok),
URL/transport/header/UTF-8/JSON/MessagePack errors. Typed decoder output is Client.json; assigning
it arbitrarily as int/function rejects. No JSON parse/serialize permission is granted by decoding a
response under HTTP's own operation. Freeze redirects/timeouts and supported MessagePack subset;
terminal network-policy/body/I/O/work/heap limits and VM-configured deadlines/cancellation must not
become recoverable transport errors. Client has no recoverable timeout; inject an AWS SDK timeout
separately as Transport Timeout.

## Implementation verification

Follow the [development standard](../../project/dev-standard.md): both VMs, threaded delivery,
minimal and extension profiles, untimed n/2n/4n work checks, and mutants for absence/error
conflation, message matching, silent defaults, permission bypass and cleanup order.
