# Outcome rules

**Proposed behavior only.** Matrix rows select one rule and a [case family](checks.md).
Every rule inherits the [cross-cutting terminal-stop/callback contract](index.md#cross-cutting-contract).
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
native adapters must preserve identity. Time.instant/monotonic integer constructors remain as listed;
this proposal does not claim those represent only genuine clock readings.

## lookup

find returns first Some, or None; never calls its predicate again after a match. last [] is None.
nth becomes index-then-list (data-last), an explicit breaking change from today's list-then-index
order, following #272 rev1's recommendation. Negative indices (including i64::MIN) return None
**before traversal or subtraction**; an index beyond the end is None. None is not Err and no panic alias remains.

## count

Negative take/drop count is Err(InvalidCount count) before traversal. Nonnegative counts retain
prefix/suffix semantics: oversize take returns the available input; oversize drop returns [].
These are deliberate count semantics, unlike a strict range request. Preserve bounded-stack order.

## utf8

Bytes.to_string becomes strict: valid UTF-8 -> Ok text, invalid -> Err(InvalidUtf8 byte_offset).
It currently replacement-decodes. No silent replacement or lossy compatibility API is added here.

## byte-lookup

Bytes.get is a safe single-element lookup: negative/out-of-range -> None; valid -> Some byte value
0..255. Preserve existing native byte-access policy/work checks even on absence; do not implement an
ungated source shortcut. Like List.nth, no ordinary data failure needs an extra Result layer.

## range

Negative/out-of-range substring and slice -> Err(InvalidRange). Slice no longer clamps silently.
Allow zero length at the end. Validate `start <= size` and `length <= size-start` without overflow;
never form `start+length` before checking. Bytes use byte positions; String.substring retains Unicode
scalar positions. Bounds refusals are data errors; allocation/work refusals remain terminal.

## parse-number

Preserve native decimal parsing grammar, including current Unicode trimming and optional plus sign;
classify syntax versus out-of-range from the typed parse error. No guessing from its Display text.
Signed/unsigned ranges remain i64/u64. Empty or malformed text is Err, not absence or zero.

## convert

Int.abs(min) -> Overflow; negative Word.of_int/too-large Word.to_int -> OutOfRange;
Char.of_int rejects negative, surrogate and >U+10FFFF values with InvalidScalar. Successful conversion
is exact. Char.to_int and formatting retain total signatures.

## numeric-alias

Remove checked_of_*/checked_add Option alternatives; use the canonical conversion/arithmetic Result.
Do not keep a second overflow-as-absence convention. This is an explicit breaking proposal.

## checked-number

Checked narrowing, add/sub/mul/neg return OutOfRange or Overflow rather than trap. Keep integer widths,
operand order and min/max constants. Explicit wrapping/saturating names retain total semantics.
Word32.to_int remains total: every u32 fits an i64.

## divide

Division/remainder by zero -> DivisionByZero. Signed min / -1 and min rem -1 retain the underlying
checked-operation overflow policy, now Err(Overflow). Do not replace them with core-operator changes.

## float-int

Float.ceil/floor return integer results today, using Rust's saturating float-to-int cast (NaN -> 0).
Propose Err(NonFinite) for NaN/infinity and Err(OutOfRange) if the **rounded** value is not in i64.
Check the exclusive f64 upper boundary 2^63; do not compare to a rounded `i64::MAX as f64` inclusively.
Float32.of_float still rounds to IEEE f32; it is not an integer checked conversion.

## env

Unset -> Ok None; present empty -> Ok(Some ""); invalid Unicode -> Err(InvalidUnicode).
After existing native capability/variable policy checks, reject an empty name, NUL or '=' as
InvalidName before lookup; do not misclassify std::env's NotPresent for invalid names as absence.
Other Unicode/punctuation in a valid name remains permitted. Capture VarError before erasure;
capability/variable allowlist denial stays terminal.

## stdin

read_line: EOF -> Ok None; blank LF line -> Ok(Some ""); remove one terminal LF, retaining a preceding
CR as today. read_stdin returns all text, including Ok "" at EOF, without trimming. Invalid UTF-8
and host read errors are structured; byte/work/resource quotas remain terminal and unreimbursed.

## stdio

Output is intentional: Ok () or structured host write/flush error, never implicit printing of an Err.
Implement consistent stack/register/threaded backend delivery; placeholder builtin stubs are not the
actual output contract. A failed output can already have written a prefix; do not retry automatically.

## filesystem

Operations return Result, including predicates. Nonexistence is Ok false for exists/is_directory/
is_regular_file; proven operational metadata failures are Err, not false. For required reads/
removes/listings, nonexistence is Err(Io(NotFound, code)). Predicates follow symlinks; a dangling
link is Ok false. For multiple allowed candidates, preserve lookup order/short-circuit true; false
requires all candidates proved negative, otherwise return the first operational failure. Encountered
policy/sandbox denial, including ambiguous PermissionDenied provenance, remains terminal. Native listings/glob/walk must not replacement-
decode OS paths: unrepresentable names -> InvalidPathEncoding. Preserve raw-path authorization,
symlink/cycle and traversal order semantics before string conversion; partial failure is Err, not
partial Ok. A failed write/remove may already have changed state; no rollback/atomicity/durability
promise or implicit retry. All Hiko policy/root/quotas stay terminal.

## fs-effect

Keep the effect's payload and identity; its resume value becomes the corresponding Result. Public
wrappers, local user providers, default Filesystem.run, metadata and both VMs must agree. run keeps
`(unit -> 'a) -> 'a`: it does not implicitly unwrap/propagate an Err returned by the callback.

## exec

Successful execution returns Ok(status, stdout, stderr), including nonzero exit; use Exited code
or Signalled optional_signal, not -1. Empty command/NUL in command or arguments -> InvalidArguments
after the existing native availability check, before executable resolution. Resolution/authorization/
fingerprint failure stays terminal, not Spawn. After authorization, OS spawn failure -> Spawn,
pipe/wait failure -> Io, invalid decoded stream -> InvalidUtf8. Preserve exact text, allowlists,
identity, per-stream limits, byte charging and kill/reap behavior. Configured exec deadline,
cancellation and quota refusals stay terminal. No shell, retry, widening or replacement decoding.

## date-parse

Supplied invalid date text -> InvalidSyntax; named zone lookup failure -> TimezoneUnavailable,
not None. Retain supported RFC/zone grammar and canonical representations. fixed_offset accepts
-1559..1559 minutes inclusive (jiff's existing +/-25:59 bound); outside -> InvalidOffset. Construct
sealed values only after successful validation. Do not classify opaque zone errors by their text.

## date-op

Operations with native clock/database/range/format failure return Date.error. Invalid format or
unrepresentable instant is Err; unavailable clock/zone discovery is operational Err. Do not invent
IO-vs-unknown-name detail absent from jiff's public error API. Pure stored-text getters and UTC
constant retain their signatures. Never unwrap a validation Result internally.

## local-zone

Return a discovered zone or Err TimezoneUnavailable, not None or fabricated UTC. Use checked
discovery instead of current TimeZone::system's UTC fallback. The existing jiff error API does not
provide a reliable public absent-vs-IO discriminator; do not infer one from messages. A future
provider proving ordinary absence would require a separately reviewed contract change.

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

Operational, effect and JSON rules continue in [rules-effects](rules-effects.md).
