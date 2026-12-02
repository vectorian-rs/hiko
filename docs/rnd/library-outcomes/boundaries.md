# Structured errors and native boundaries

Part of the [#272 proposal](index.md). Error ownership and native migration obligations for the
matrix rows. Not an ABI registry or capability specification; no tag/encoding here is deployed.

## Error declarations

Use module-owned datatypes, not `type error = string`. Constructor names below are proposed public
cases; product payloads use existing tuples/Option, not records. Shared cause vocabulary does not
make unrelated modules' error types interchangeable.

| Owner | Proposed cases / payload meaning |
|---|---|
| List | `InvalidCount of int` |
| Bytes | `InvalidUtf8 of int` (byte offset); `InvalidRange of int * int` (start/count) |
| String | `InvalidRange of int * int` (scalar start/count) |
| Char | `InvalidScalar of int` |
| Int | `InvalidSyntax`; `OutOfRange`; `Overflow` |
| Word | `InvalidSyntax`; `OutOfRange` |
| Int32Error/Word32Error | Each owns `OutOfRange`; `Overflow`; `DivisionByZero` |
| Float | `NonFinite`; `OutOfRange` (checked ceil/floor) |
| Env | `InvalidName`; `InvalidUnicode` (do not echo the environment value) |
| Stdio | `Io of io_cause`; `InvalidUtf8 of int` |
| Filesystem | `Io of io_cause`; `InvalidUtf8 of int`; `InvalidPathEncoding`; `InvalidPattern` |
| Exec | `InvalidArguments`; `Spawn of io_cause`; `Io of io_cause`; `InvalidUtf8 of stream * int` |
| Time | `NegativeDuration`; `Overflow`; `ClockUnavailable`; `Timer of io_cause` |
| Date | `InvalidSyntax`; `TimezoneUnavailable`; `InvalidOffset`; `OutOfRange`; `InvalidFormat`; `ClockUnavailable` |
| RandomError | `InvalidCount of int`; `InvalidBound of int`; `EntropyUnavailable of O<int>` (OS code) |
| Regex | `InvalidPattern of O<int>` (offset where supplied by the typed compiler error) |
| Json | `InvalidSyntax of int * int` (line/column); `NonFinite`; `WrongKind`; `InvalidIndex of int` |
| JsonReader | `Syntax of syntax_reason * int`; `WrongKind of int`; `NumberRange of int`; `IntegerTokenRequired of int`; `NonFinite of int`; `Underflow of int`; `Consumed of int`; `UnconsumedChild of int`; `Closed` |
| Format | `UnknownSpecifier of int`; `WrongItemKind of int`; `MissingItem of int`; `ExtraItems of int`; `WidthCountMismatch` |
| Log | `InvalidLevel`; `Environment of Env.error`; `Clock of Time.error`; `InvalidTimestamp`; `Output of Stdio.error` |
| Report | `Output of Stdio.error` |
| Fiber | `Child of Fiber.child_error`; `InvalidCount of int`; `EmptyInput` |
| Client | `InvalidRequest`; `Transport of transport_cause`; `InvalidUtf8 of int`; `InvalidHeader`; `JsonDecode of int * int` (line/column); `MessagePackDecode` |
| Config | `InvalidProfile of profile_reason`; `CredentialsUnavailable`; `ExpiredSso`; `Io of io_cause`; `SsoService of service_info` |
| S3/SQS/CloudWatch | Each owns `Configuration of Config.error`; `InvalidRequest`; `Transport of transport_cause`; `Service of service_info`; `InvalidResponse of response_reason` |
| Issue | `Failed of issue_cause`; `UpdateFailed of int * issue_cause` (completed action count) |

Supporting types are also **new declarations** in their listed owner, not another public result
family or new language syntax. Int32Error, Word32Error and RandomError are proposed public companion
namespaces exported from their existing source files. Their operational modules keep opaque `t`
ascriptions and existing runtime representations. Current signatures accept type/val specs, not
public datatype specs or uppercase constructor val specs; simply adding error constructors inside
those signatures does not work. Companion errors avoid a language extension or primitive-to-boxed
ABI change. Value-only Env/Exec/String/Stdio/Regex ascriptions can instead be replaced by explicit
function annotations and source-local private helpers when exposing their own error datatypes.
Time and Date need the same: they export `error` and keep public `Instant`/`Monotonic`
constructors, which a signature cannot express. Seal `duration`/`date`/`timezone` with a
source-local representation and exported checked functions instead of `:>` (see
[checks P](checks.md#p)), or use companion namespaces as for Int32.
All affected schemes/privacy and resolved exports require implementation tests.

Other supporting types:

- Filesystem must distinguish proven operational IO failure from native path/sandbox denial. A bare
  cap_std PermissionDenied can be ambiguous: retain terminal treatment unless typed provenance
  proves an ordinary OS failure. Never match the rendered escape-denial message or downgrade it to
  Io PermissionDenied. The exact adapter/provenance solution remains a Gate 1 native-plan
  obligation.
- Each owner using `io_cause` defines `io_kind = NotFound | PermissionDenied | AlreadyExists |
  InvalidInput | TimedOut | Interrupted | Other`, and `io_cause = io_kind * O<int>`. Map typed OS
  kinds to these categories; retain a raw OS code when available. Other is an explicit typed
  category, not an error-message classifier. Never place OOM/VM limits/cancellation here.
- Exec defines `stream = Stdout | Stderr`; `status = Exited of int | Signalled of O<int>`.
- Format error positions are zero-based Unicode-scalar offsets of `%`; a lone final `%` is
  UnknownSpecifier too. ExtraItems carries the unused item count. Recognize only d/b/s/f/%%;
  scan left-to-right, diagnose unknown specifier before missing/mismatched argument.
- Json/Client JSON-decode positions follow serde_json: one-based line and byte column, with column
  zero permitted for empty input/line-start EOF. UTF-8 offsets are zero-based within supplied bytes,
  the read_line operation's line/read_stdin input, or named captured Exec stream; reader offsets
  are absolute. Regex offset is None where its public compiler API provides no typed location.
- Client and each AWS service owner define `transport_cause = Connect | Tls | Protocol |
  OtherTransport`; AWS owners add `Timeout`. Use typed library categories, not URL/body/stderr
  text matching. Every Client request runs under the VM-configured HTTP timeouts, which stay
  terminal, so Client has no recoverable timeout. An SDK/provider timeout in AWS is data;
  VM-configured exec/queue/global deadlines and cancellation remain terminal.
- Config and each service owner use `service_info = O<string> * O<int> * O<string>`: machine service
  code, HTTP status and request ID. A missing field remains None; no invented authorization code.
- Config defines `profile_reason = MissingProfile | UnsupportedProvider | MissingSsoField |
  InvalidConfig | InvalidCache`. This preserves the existing direct-SSO-only policy, not another
  credentials source or an environment/profile fallback.
- Each service owner defines `response_reason = MissingRequiredField of string |
  EmptyRequiredField of string | MalformedResponse`; field labels are fixed schema names, not data.
- Issue defines `issue_cause = Spawn of io_cause | Io of io_cause | CommandFailed of O<int> |
  CommandSignalled of O<int> | InvalidIssueNumber | InvalidUpdate | InvalidResponse`. No
  authentication classification is possible merely from a gh exit code; keep that limitation
  visible.
- Fiber exposes `child_error = BuiltinFiber.error` and checked constructor aliases RuntimeError,
  Cancelled, FuelExhausted, AlreadyJoined, HeapObjectLimitExceeded, so callers can inspect Child
  without importing a protected namespace. Preserve their native tags/payloads; these data
  constructors grant no runtime authority. Existing child RuntimeError messages are preserved, not
  newly sanitized or implicitly printed by this migration.
- Json's serde_json parser exposes line/column/category, not every internal syntax code. Map
  malformed or unrepresentable number text to InvalidSyntax using that typed API; never parse its
  Display text to invent a range classification. Keep existing successful numeric conversions
  unchanged. **Gate 1 blocker:** serde_json also groups its recursion-limit refusal under Syntax.
  Therefore mapping every Syntax error to InvalidSyntax would incorrectly recover a resource guard.
  Specify typed depth enforcement/adaptation preserving the existing boundary before implementation;
  neither message matching, a silent extra full parse, nor changed numeric acceptance is acceptable.
- JsonReader defines `syntax_reason = UnexpectedEnd | UnexpectedToken | InvalidString |
  InvalidNumber | OtherSyntax`. Map every typed jiter syntax variant to one category explicitly;
  OtherSyntax is for remaining known syntax variants, never a terminal/resource catch-all.

Do not include raw secrets, file contents, response bodies, cached SSO token JSON or subprocess
stderr in an automatic renderer. Errors expose classified causes, offsets/codes and safe schema
labels. Preserve CLI source spans/context when the failure is terminal; an Err is ordinary data and
is not implicitly printed. A caller may deliberately choose what to report.

## Native adaptation contract

1. Classify **before erasure**: `VarError`, IO/UTF-8/parse errors, regex error kinds, JSON reader
   ErrorKind, HTTP errors, SDK SdkError/service metadata and subprocess ExitStatus must survive
   until conversion. A facade around `Result<Value,String>` cannot recover this information.
2. Keep two channels: ordinary typed data failure versus terminal VM/policy/resource failure.
   Authorization, current-process allocation/quotas/cancellation, runtime shutdown and internal
   invariant faults stay on the terminal channel. Remote throttling/service failure is data;
   the current process exhausting memory is not. Child join follows its separate existing contract.
3. Recommend a protected raw outcome represented conceptually as
   `O<payload> * O<native_error_fields>`: exactly `(Some payload,None)` or `(None,Some error)`.
   This avoids a fake handle/dummy payload on failure. Native error fields carry kind, optional
   numeric code, optional service code, optional byte offset and safe detail; no rendered message
   is the discriminator. This is a proposed private shape, **not** a public structural record.
4. Source wrappers build their own error and Std.Result constructors. Reuse #258's validated
   canonical Option descriptor for any native Option values; do not assume any same-spelling user
   datatype has that ABI. Do not create an implicit privileged Result family.
5. Centralize/check the operation-specific shape, allowed kind tags, fields and ownership in
   builtin/extension metadata. Unknown tags or both/neither outcome branches are invariants, not
   a generic recoverable error. Avoid duplicated unchecked number/tag tables in Rust and HML.
6. Decide and validate the exact protected layout, error allocation pre-admission and all existing
   raw-call-site migrations in #272's implementation plan before Gate 1. The tuple above is a
   recommendation, not permission to silently widen/recode native encodings or retain two APIs.
   No new public panic/checked compatibility pair; make ABI changes explicit and migrate callers.
7. Charge success/error containers and strings, preserve roots across GC, and preserve the original
   error when cleanup itself fails. If building an Err exhausts current-process resources, that is
   a terminal stop, not free allocation or a replacement successful result.
8. A public pure helper may compose without a new primitive. If parsed-value JSON queries replace
   raw text queries, settle their visited-node/byte charging explicitly; do not serialize/reparse
   merely to estimate work, reset a budget or claim an uncalibrated speedup. Existing quota values,
   guards and capability ownership remain; exact new admission/charging details are a Gate 1 item.

## Boundary/caller map

The row's native references plus this map cover direct calls and important delegation paths.
Source links point at the baseline tree's files; inspect worker/threaded paths too, not just stubs.

| Public owners | Native owner / migration obligation |
|---|---|
| Bytes/String/Char/Int/Word/Float | [bytes](../../../crates/hiko-vm/src/builtins/bytes.rs), [string](../../../crates/hiko-vm/src/builtins/string.rs), [convert](../../../crates/hiko-vm/src/builtins/convert.rs), [math](../../../crates/hiko-vm/src/builtins/math.rs): capture input/range/UTF-8 causes before String conversion; migrate Format/Log native uses too. |
| Int32/Word32/Float32 | [numeric](../../../crates/hiko-vm/src/builtins/numeric.rs): preserve packed widths, min/max, operand order and IEEE behavior; changed checked adapters share metadata/shape checks. |
| Env/Log.from_env | [env](../../../crates/hiko-vm/src/builtins/env.rs): current VarError-to-empty collapse must disappear; Log must not bypass the corrected facade with a raw string helper. |
| Stdio/Log/Report | [stdio](../../../crates/hiko-vm/src/builtins/stdio.rs), [VM host](../../../crates/hiko-vm/src/vm/host.rs), [backend](../../../crates/hiko-vm/src/io_backend.rs): output builtin stubs are not write implementations; update sync, runtime and threaded delivery. |
| Filesystem/Path | [filesystem](../../../crates/hiko-vm/src/builtins/filesystem.rs), [path](../../../crates/hiko-vm/src/builtins/path.rs), backend/provider clauses: separate OS NotFound/PermissionDenied from Hiko root-policy denial before rendering. Pure join remains path construction, not access or a confinement proof. |
| Exec | [exec](../../../crates/hiko-vm/src/builtins/exec.rs), VM host/backend: preserve exit status/signal, exact text, executable identity and bounded reads. |
| Time/Date/Log | [time](../../../crates/hiko-vm/src/builtins/time.rs), [date](../../../crates/hiko-vm/src/builtins/date.rs), timer backend: do not fabricate epoch/UTC or introduce Date grants for Log. |
| Random/Regex/Hash | [random](../../../crates/hiko-vm/src/builtins/random.rs), [regex](../../../crates/hiko-vm/src/builtins/regex.rs), [hash](../../../crates/hiko-vm/src/builtins/hash/mod.rs): RNG seed/hash stay total; preserve guards and native admission. |
| Json/Http decoded bodies | [JSON](../../../crates/hiko-vm/src/builtins/json.rs), [typed JSON](../../../crates/hiko-vm/src/builtins/json_value.rs), [HTTP client](../../../crates/hiko-vm/src/builtins/http/client.rs), backend: use the one runtime-owned JSON type/layout, no unconstrained decoder result. |
| JsonReader | [reader error kinds](../../../crates/hiko-json/src/error.rs), [VM dispatch](../../../crates/hiko-vm/src/vm/json_reader.rs), [owner ledger](../../../crates/hiko-vm/src/heap/json_reader.rs): classify typed errors before Display, preserve lease/close/refund and pin. |
| Fiber/FiberInternal | [process builtins](../../../crates/hiko-vm/src/builtins/process.rs), runtime join handling: wrap child error data only, not caller failures; private helpers still participate in cancellation/reaping. |
| AWS/Sre | [AWS extension](../../../extensions/hiko-ext-aws/src/lib.rs): capture typed causes before format_aws_error/load_sdk_config String erasure; preserve SDK optional fields and lazy auth. |
| Github | [Github extension](../../../extensions/hiko-ext-github/src/lib.rs): retain ExitStatus before bool conversion; remove manual JSON interpolation and capture/trim/lossy decoding assumptions. |

## Effects, library dependencies and optional fields

Filesystem and Log effect payloads/identities remain stable, but resumed results become typed
Result. Update return metadata, custom providers, default handlers, continuation checks, examples
and both VM paths together. A handler preserving f's return type does not implicitly propagate an
emit/read Err: the user must bind/map it. Do not confuse local effect handling with async runtime
transitions.

Client.json transparently aliases the one runtime-owned JSON type, letting HTTP-only builds name
its typed response without importing the feature-gated Std.Json facade. Client.JsonDecode owns
line/column data rather than depending on Json.error. Neither the type alias nor native response
decoding grants json.parse/to_string leaves; retain HTTP-only feature-profile tests.

Every new Result/Option/error reference needs an explicit import/dependency after #258. In
particular, Github must require Std.Result, and Http/Hash package dependencies must reflect actual
new imports rather than ambient authority. Hash's total hash wrapper needs no artificial Result
import. No availability or source import grants permission; migrate only required explicit leaves.

SDK absence must be read before unwrap_or/default: S3 requires a present nonempty name; creation
date and ARN stay optional. CloudWatch requires name/state; optional transition date/reason survive
into getters and Sre's optional `since`. Present-empty optional values are Some "". Keep legacy name
and date validation for the domain plan, not ad hoc creation-only rules in these adapters.

## Github update and service limits

Issue.update_spec builds an opaque action list; private adaptation sends tagged action arguments to
the existing native update operation, not JSON strings. Native decoding is checked against owner
metadata. Deliberate change from today's one batched edit followed by close/reopen: execute
actions left-to-right, one gh call each, stop at the first failure, and return the final view on
success. Record completed action count on failure, including failure of the final view. An update
is **not atomic**. Pass values as argument-array values (or `--flag=value` where required by gh),
never shell fragments; titles/labels containing quotes, newlines or leading flags stay literal.

This does not add exhaustive listing. Github.list_open retains 100; current S3.list_buckets has one
send and no pagination loop. Do not describe either as all-account/all-issue completeness. Separate
pagination/sorting work is needed for an exhaustive S3 demonstration. No live write is a test here.

## Extension native ABI map

Migration obligations for the [extension matrix](extensions.md), not deployed signatures. All
eleven registered native extension functions are listed, including handle builders with no
ordinary data failure.
`N<T>` below means the proposed protected native outcome for T, not a public Hiko type or approved
numeric encoding. Capture typed causes before existing `(ok,payload,message)` erasure.

### AWS

Baseline registry: [AWS extension](../../../extensions/hiko-ext-aws/src/lib.rs).
Host handle types remain `aws_config`, `aws_s3_client`, `aws_sqs_client`, `aws_cloudwatch_client`.
They are opaque/send-restricted resources, not Results or structural record payloads.

| Registered name | Baseline signature | Proposed private boundary | Public route / ordinary failure |
|---|---|---|---|
| `aws_config_sso_profile` | `string -> aws_config` | Same handle result; profile allowlist and admission terminal | Config.sso_profile; no eager SSO loading/validation, service use later yields Config.error |
| `aws_s3_client` | `aws_config -> aws_s3_client` | Same handle result; service policy/admission terminal | S3.client; SDK initialization stays lazy |
| `aws_sqs_client` | `aws_config -> aws_sqs_client` | Same handle result; service policy/admission terminal | SQS.client; SDK initialization stays lazy |
| `aws_cloudwatch_client` | `aws_config -> aws_cloudwatch_client` | Same handle result; service policy/admission terminal | CloudWatch.client; SDK initialization stays lazy |
| `aws_s3_list_buckets` | `aws_s3_client -> bool * (string * string * string) list * string` | `aws_s3_client -> N<(string * O<string> * O<string>) list>` | S3.list_buckets: Configuration/InvalidRequest/Transport/Service/InvalidResponse |
| `aws_sqs_list_queues` | `aws_sqs_client -> bool * string list * string` | `aws_sqs_client -> N<string list>` | SQS.list_queues: same cause classes, SQS-owned error |
| `aws_cloudwatch_describe_alarms` | `aws_cloudwatch_client -> bool * (string * string * string * string * string) list * string` | `aws_cloudwatch_client -> N<(string * string * string * O<string> * O<string>) list>` | CloudWatch.alarms -> Sre.checks; preserve optional transition date/reason |

Native SDK extraction validates required fields and preserves optional fields **before** source
conversion. Bucket/alarm names, alarm state and queue URLs are required nonempty fields: missing/
empty -> InvalidResponse. A present, unfamiliar alarm state remains data mapped to Health.Unknown,
not a fabricated failure or absent state. Do not infer None from an empty optional string or leave
source wrappers to guess which `unwrap_or("")` was used. Do not reclassify every service failure as
string transport failure.

Retain current traversal and presentation, not a new completeness/precision contract:

- S3/SQS each consume one SDK `.send()` response, not an explicit paginator; existing SDK retries
  are unchanged. This proposal adds no pagination loop or claim of one physical network attempt.
- CloudWatch retains its metric+composite all-pages paginator, page order, metric rows followed by
  composite rows within each page. A later page failure fails the whole operation, not partial Ok.
- CloudWatch prefers transition time, then updated time, else None; present times retain existing
  whole-second formatting. S3 creation dates retain the SDK's existing text/precision.
- CloudWatch source stays `Namespace/MetricName` when both are present, otherwise `metric math`;
  composites use `composite`. This deliberately derived display label is not lossless namespace/
  metric metadata. Restoring subsecond precision/raw source fields needs separate model review.

Keep the existing direct SSO credential source only: named allowed profile, its allowed SSO config
and cached token. Static/env/IMDS/process/web-identity sources and endpoint overrides remain
refused. Expired cached SSO data is recoverable ExpiredSso; it does not authorize refresh or another
source. A disallowed profile/service is terminal policy denial, not Configuration(InvalidProfile).

Retain typed SDK categories until mapping: construction/input -> InvalidRequest, dispatch/timeout
-> Transport, HTTP service error -> Service with optional machine code/status/request ID, invalid
response -> InvalidResponse. Configuration load failures retain Config.error. Map known typed
causes explicitly; never inspect a formatted AWS message to recover a code or authentication cause.

### Github

Baseline registry: [Github extension](../../../extensions/hiko-ext-github/src/lib.rs).
No resource handle is currently exposed. Require Std.Result explicitly in the extension/source
manifest; do not rely on a previous import supplying it. Availability is not repo permission.

| Registered name | Baseline signature | Proposed private boundary | Public route / ordinary failure |
|---|---|---|---|
| `github_issue_create` | `string * string * string -> bool * string * string` | `string * string * string -> N<string>` | Issue.create: Spawn/Io/CommandFailed/CommandSignalled/InvalidResponse |
| `github_issue_view` | `string * int -> bool * string * string` | `string * int -> N<string>` | Issue.view: same plus InvalidIssueNumber |
| `github_issue_update` | `string * int * string -> bool * string * string` | `string * int * (int * string) list -> N<string>` | Issue.update: structured action sequence; error includes completed action count |
| `github_issue_list` | `string -> bool * string * string` | `string -> N<string>` | Issue.list_open: Spawn/Io/CommandFailed/CommandSignalled/InvalidResponse; still limit 100 |

The raw update action tag identifies SetTitle/SetBody/AddLabel/RemoveLabel/Close/Reopen; text
remains literal data. The actual tag numbers, schema generation/checking and admission belong in
approved metadata, not a second table invented here. Close/Reopen carry an empty unused text field.
A bad private tag is an invariant, not user-supplied JSON parsing. Issue.update_spec's opaque source
value is adapted privately; neither its constructor nor arbitrary raw tag lists are public request
APIs.

Retain process ExitStatus **before** converting it to bool. Spawn/pipe/wait failure is not the same
as nonzero exit or a successful empty/malformed response. Do not parse stderr for
auth/not-found/status. For successful create, remove only the response protocol's terminal line
delimiter, then require a nonempty URL; view/list/update output remains JSON text, including
meaningful whitespace in JSON string values. Invalid UTF-8/invalid protocol JSON is InvalidResponse,
not replacement-decoded text. Use a schema/JSON parser at this host boundary under the owning
operation, not an implicit JSON capability grant to arbitrary script code. Repository allowlists
remain checked before spawning. Validate positive issue numbers and all action strings (NUL is
InvalidUpdate) before any action; empty strings are otherwise literal data and provider-side
validation may fail normally. Non-update errors use Failed; all update errors use
UpdateFailed(completed,cause), including zero for preflight and n for final view. Count means
previous actions acknowledged successful by gh, not proof the failing action had no remote effect.
Even create returning Err can have created the issue before response failure; recovery is not a
retry/idempotency guarantee.

### Minimal profiles and failure order

- Build/typecheck each enabled extension with explicit package/module requirements; disabled
  extensions cannot leave ambient types/functions available. No Config/client constructor performs
  network/credential IO merely to make a recoverable Result.
- Deny profiles/services/repos with otherwise valid input: terminal stop before native access.
  Separately test malformed data with allowed mocked authority. A pure request builder grants none.
- Current gh `Command::output()` erases spawn-versus-wait/read stage and buffers streams before
  conversion. Split those typed failure sites for Spawn versus Io; no bounded raw capture/RSS claim
  follows from admitting a returned string. The native plan must specify capture/charging on both
  success and failure. This proposal does not certify pre-existing native buffering bounds.
- Native host work, I/O bytes, shared resource slots, heap/root admission and cleanup retain their
  existing checks. The new success/error envelope is not free, and native error details do not carry
  secret contents or unbounded raw SDK/gh output.
- Preserve async delivery/cancellation and the original error through cleanup. Do not turn worker
  shutdown/current-process limit failures into service errors. No live operation is required here.
