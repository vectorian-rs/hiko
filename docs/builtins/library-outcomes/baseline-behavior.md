# Baseline behavior and deliberate deltas

Snapshot: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`. The matrix supplies **each export's current
scheme/declaration**, source location and proposed disposition. This page summarizes the baseline
failure/absence patterns shared by changed rows; [rules](rules.md) and
[operational rules](rules-effects.md) specify the proposed replacements.

Unless already exposed as a library result/option below, a current native validation/IO failure
travels as a VM failure, not a structured returned error. Its observation through Fiber's existing
child boundary is separate. `same` rows retain their current behavior; a type probe alone proves
neither behavior nor a native error classification.

| Exports / family | Current behavior relevant to migration | Deliberate proposal |
|---|---|---|
| List.find/last/nth | No match/empty/out-of-range panics. nth recurses on negative indices and may overflow at min int. | Option, explicit negative guard; nth becomes index-then-list as recommended in #272 rev1 |
| List.take/drop | Negative count consumes all finite input (take copies it, drop returns []), subject to decrement overflow/resource failure. | InvalidCount before traversal; explicit breaking change, not accidental compatibility |
| Option helpers | Existing defaults are eager values; no lazy fallback pair is exported. | Retain explicit eager helpers and add separately named lazy callbacks |
| Result.tee/tee_err | Callback may return anything and its return value is discarded. | Require unit callbacks so ignoring a nested Result is explicit |
| Bytes.to_string | Replacement-decodes invalid UTF-8. | InvalidUtf8 with byte offset |
| Bytes.get/slice | Invalid index/negative range fails; slice clamps oversized ranges and starts past end. | Single-element absence is Option; invalid bulk ranges use Result, no clamping |
| String.substring | Negative/oversized nonzero ranges fail; zero-length past end currently returns empty. | Strict checked Result including start <= scalar length for zero length |
| Numeric parsers/converters | Several invalid conversions/parses fail or use Option checked duplicates. Int.abs(min) cannot represent its result. | One checked Result operation per purpose; remove listed checked_* duplicates |
| Float.ceil/floor | Rust integer casts saturate; NaN becomes 0. | NonFinite/OutOfRange rather than a fabricated integer |
| Env.get | Missing, non-Unicode and present-empty collapse to empty string. Invalid names can also appear NotPresent. | Result<Option<string>,error>, explicit valid-name check after native policy checks |
| Stdio.read_line/read_stdin | EOF line and blank LF line both become empty; UTF-8/IO failure is not returned data. | EOF Option versus successful empty, typed read failure |
| Stdio output | Output occurs through VM interception, not the placeholder Rust stub's return shape; failed writes stop. | Structured write/flush errors, retaining visible-prefix behavior |
| Filesystem effects/run | Resume bare values; predicates can collapse OS failure to false, and enumeration replacement-decodes OS names. | Result resume values, false only for absence, strict representable path names; no transaction guarantee |
| Exec.run | Exit code/stdout/stderr tuple; abnormal termination uses -1; validation/IO failures stop. | Typed status and operational errors, but identity/authorization/deadline failures remain terminal |
| Time | Duration constructor public; from_ms already rejects negatives, but forging is possible. Differences subtract before deciding None; arithmetic can fail. | Seal construction, checked arithmetic and Option for genuinely absent nonnegative difference |
| Date | Dt/Tz are public string wrappers; parsers expose Option; native false/empty can erase reasons. Local discovery uses UTC fallback. | Seal validated construction; typed error, checked local discovery without fallback |
| Random | Opaque generator state; invalid counts/bounds/entropy acquisition can fail rather than return a typed cause. | Preserve state ABI and deterministic sequence; companion RandomError and checked operations |
| Regex | Invalid compilation stops; replacement follows regex crate substitution syntax. | Typed invalid-pattern data, preserve replacement syntax and resource guard failures |
| Format | Mismatch/missing items render placeholder strings; final % is literal and extra items are ignored; width-count mismatch is permissive. | Typed error with deterministic position/precedence; retain explicitly defined width rendering |
| Log | Level/environment helpers can default; formatting/emission/provider results do not expose the new error family. | Absence/error separation, explicit defaults and Result-returning log sink/effect paths |
| Json text queries | Reparse text on access; missing versus null and sentinel empty/zero results obscure outcomes. DOM parse/serialize failures stop. | Typed paths over parsed values, checked kind/absence, same native policy leaves; no DOM numeric-policy rewrite |
| JsonReader | Syntax/range/state/closed failures stop and invalidate owner; cursor end is already None/false; selected copy ignores unread suffix. | Recoverable data errors still invalidate; retain cleanup, terminal limits and suffix semantics |
| Fiber | Public internal helper structure; native child-error type alias; all/any convenience checks can fail explicitly. | Private helpers, inspectable child wrapper and bulk input errors; no flattening arbitrary callback Results |
| Sre/Report | Health since is string; report writes return overall status, while sink failure stops. | Carry optional since, Result on explicit output; existing ordering/escaping unchanged |
| AWS service exports | Std.Result with string errors; SDK optional metadata collapses to empty text, required missing fields may be fabricated empty. | Typed service/config causes, required response validation and optional metadata; existing pagination/precision retained |
| Github exports | Own result family/string errors. run_gh trims/lossy-decodes output and reduces status to success bool. | Std.Result and typed process causes; preserve response content, no stderr classification |
| Issue.update_spec/update | Handwritten JSON does not escape action values. Update struct rejects duplicate fields; edit flags are batched in fixed order, then Close/Reopen. Input action order is not faithfully executed. | Opaque ordered action list, exact literal arguments and completed-action counts; explicitly non-atomic and no automatic retry |
| Client.request_json/msgpack | Decoded runtime JSON has an unsound unconstrained result type variable; transport/decoding failures stop. | Canonical typed Client.json plus structured failure; non-2xx responses remain caller policy |
| Exposed helpers/type aliases | Some undocumented helpers are callable; CloudWatch tuple getters infer more general schemes than model aliases. | Private/obsolete helpers and explicit narrowed model getter schemes, not silently ignored exports |

## Existing semantics deliberately retained

- Pure predicates/maps/folds, constructor payloads and caller-chosen eager fallback/discard operations
  remain ordinary source operations, subject to the explicit changed-row rules.
- Explicit wrapping/saturation, f32/IEEE operations, panic/test/exit/join_or_fail choices remain explicit.
- Model aliases are still tuples/strings, not records/refined domains; Date/duration sealing is the
  specifically proposed invariant boundary, not approval for #273's larger model migration.
- All capability and current-process resource boundaries remain enforced. Making an ordinary error
  recoverable does not authorize retries, partial success, rollback, error printing or more authority.
- S3/SQS one-response behavior, CloudWatch's existing all-pages ordering/whole-second presentation,
  and Github list_open's limit 100 are detailed in the [extension map](native-extensions.md).
