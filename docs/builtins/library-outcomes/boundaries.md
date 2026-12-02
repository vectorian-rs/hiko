# Structured errors and native boundaries

**Proposal.** Public signatures are in the matrix; this page makes their error ownership and native
migration obligations explicit. It is not an active ABI registry, capability specification or an
approved implementation design. No numeric tag/encoding below is deployed by this documentation PR.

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
All affected schemes/privacy and resolved exports require implementation tests.

Other supporting types:

- Filesystem must distinguish proven operational IO failure from native path/sandbox denial.
  A bare cap_std PermissionDenied can be ambiguous: retain terminal treatment unless typed provenance
  proves an ordinary OS failure. Never match the rendered escape-denial message or downgrade it to
  Io PermissionDenied. The exact adapter/provenance solution remains a Gate 1 native-plan obligation.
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
- Client and each AWS service owner define `transport_cause = Timeout | Connect | Tls | Protocol |
  OtherTransport`. Use typed library categories, not URL/body/stderr text matching. Provider/OS
  transport timeout is data; VM-configured HTTP/exec queue/global deadlines and cancellation remain
  terminal policy/resource controls, including typed library timeouts caused by those controls.
- Config and each service owner use `service_info = O<string> * O<int> * O<string>`: machine service
  code, HTTP status and request ID. A missing field remains None; no invented authorization code.
- Config defines `profile_reason = MissingProfile | UnsupportedProvider | MissingSsoField |
  InvalidConfig | InvalidCache`. This preserves the existing direct-SSO-only policy, not another
  credentials source or an environment/profile fallback.
- Each service owner defines `response_reason = MissingRequiredField of string |
  EmptyRequiredField of string | MalformedResponse`; field labels are fixed schema names, not data.
- Issue defines `issue_cause = Spawn of io_cause | Io of io_cause | CommandFailed of O<int> |
  CommandSignalled of O<int> | InvalidIssueNumber | InvalidUpdate | InvalidResponse`. No authentication classification
  is possible merely from a gh exit code; keep that limitation visible.
- Fiber exposes `child_error = BuiltinFiber.error` and checked constructor aliases RuntimeError,
  Cancelled, FuelExhausted, AlreadyJoined, HeapObjectLimitExceeded, so callers can inspect Child
  without importing a protected namespace. Preserve their native tags/payloads; these data constructors
  grant no runtime authority. Existing child RuntimeError messages are preserved, not newly sanitized
  or implicitly printed by this migration.
- Json's serde_json parser exposes line/column/category, not every internal syntax code. Map malformed
  or unrepresentable number text to InvalidSyntax using that typed API; never parse its Display text
  to invent a range classification. Keep existing successful numeric conversions unchanged.
  **Gate 1 blocker:** serde_json also groups its recursion-limit refusal under Syntax. Therefore
  mapping every Syntax error to InvalidSyntax would incorrectly recover a resource guard. Specify
  typed depth enforcement/adaptation preserving the existing boundary before implementation;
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

Filesystem and Log effect payloads/identities remain stable, but resumed results become typed Result.
Update return metadata, custom providers, default handlers, continuation checks, examples and both
VM paths together. A handler preserving f's return type does not implicitly propagate an emit/read
Err: the user must bind/map it. Do not confuse local effect handling with async runtime transitions.

Client.json transparently aliases the one runtime-owned JSON type, letting HTTP-only builds name
its typed response without importing the feature-gated Std.Json facade. Client.JsonDecode owns
line/column data rather than depending on Json.error. Neither the type alias nor native response
decoding grants json.parse/to_string leaves; retain HTTP-only feature-profile tests.

Every new Result/Option/error reference needs an explicit import/dependency after #258. In
particular, Github must require Std.Result, and Http/Hash package dependencies must reflect actual
new imports rather than ambient authority. Hash's total hash wrapper needs no artificial Result
import. No availability or source import grants permission; migrate only required explicit leaves.

SDK absence must be read before unwrap_or/default: S3 requires a present nonempty name; creation date
and ARN stay optional. CloudWatch requires name/state; optional transition date/reason survive into
getters and Sre's optional `since`. Present-empty optional values are Some "". Keep legacy name and
date validation for the domain plan, not ad hoc creation-only rules in these adapters.

## Github update and service limits

Issue.update_spec builds an opaque action list; private adaptation sends tagged action arguments to
the existing native update operation, not JSON strings. Native decoding is checked against owner
metadata. Execute actions left-to-right, stop at the first failure, and return the final view on
success. Record completed action count on failure, including failure of the final view. An update
is **not atomic**. Pass values as argument-array values (or `--flag=value` where required by gh),
never shell fragments; titles/labels containing quotes, newlines or leading flags stay literal.

This does not add exhaustive listing. Github.list_open retains 100; current S3.list_buckets has one
send and no pagination loop. Do not describe either as all-account/all-issue completeness. Separate
pagination/sorting work is needed for an exhaustive S3 demonstration. No live write is a test here.
