# Extension native ABI map

**Proposed migration obligations, not deployed signatures.** This complements the per-export
[extension matrix](extensions.md) and [boundary schema](boundaries.md). All eleven registered
native extension functions are listed, including handle builders with no ordinary data failure.
`N<T>` below means the proposed protected native outcome for T, not a public Hiko type or approved
numeric encoding. Capture typed causes before existing `(ok,payload,message)` erasure.

## AWS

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
and cached token. Static/env/IMDS/process/web-identity sources and endpoint overrides remain refused.
Expired cached SSO data is recoverable ExpiredSso; it does not authorize refresh or another source.
A disallowed profile/service is terminal policy denial, not Configuration(InvalidProfile).

Retain typed SDK categories until mapping: construction/input -> InvalidRequest, dispatch/timeout
-> Transport, HTTP service error -> Service with optional machine code/status/request ID, invalid
response -> InvalidResponse. Configuration load failures retain Config.error. Map known typed
causes explicitly; never inspect a formatted AWS message to recover a code or authentication cause.

## Github

Baseline registry: [Github extension](../../../extensions/hiko-ext-github/src/lib.rs).
No resource handle is currently exposed. Require Std.Result explicitly in the extension/source
manifest; do not rely on a previous import supplying it. Availability is not repo permission.

| Registered name | Baseline signature | Proposed private boundary | Public route / ordinary failure |
|---|---|---|---|
| `github_issue_create` | `string * string * string -> bool * string * string` | `string * string * string -> N<string>` | Issue.create: Spawn/Io/CommandFailed/CommandSignalled/InvalidResponse |
| `github_issue_view` | `string * int -> bool * string * string` | `string * int -> N<string>` | Issue.view: same plus InvalidIssueNumber |
| `github_issue_update` | `string * int * string -> bool * string * string` | `string * int * (int * string) list -> N<string>` | Issue.update: structured action sequence; error includes completed action count |
| `github_issue_list` | `string -> bool * string * string` | `string -> N<string>` | Issue.list_open: Spawn/CommandFailed/CommandSignalled/InvalidResponse; still limit 100 |

The raw update action tag identifies SetTitle/SetBody/AddLabel/RemoveLabel/Close/Reopen; text remains
literal data. The actual tag numbers, schema generation/checking and admission belong in approved
metadata, not a second table invented here. Close/Reopen carry an empty unused text field. A bad
private tag is an invariant, not user-supplied JSON parsing. Issue.update_spec's opaque source value
is adapted privately; neither its constructor nor arbitrary raw tag lists are public request APIs.

Retain process ExitStatus **before** converting it to bool. Spawn/pipe/wait failure is not the same as
nonzero exit or a successful empty/malformed response. Do not parse stderr for auth/not-found/status.
For successful create, remove only the response protocol's terminal line delimiter, then require a
nonempty URL; view/list/update output remains JSON text, including meaningful whitespace in JSON
string values. Invalid UTF-8/invalid protocol JSON is InvalidResponse, not replacement-decoded text.
Use a schema/JSON parser at this host boundary under the owning operation, not an implicit JSON
capability grant to arbitrary script code. Repository allowlists remain checked before spawning. Validate positive issue numbers and all
action strings (NUL is InvalidUpdate) before any action; empty strings are otherwise literal data
and provider-side validation may fail normally. Non-update errors use Failed; all update errors
use UpdateFailed(completed,cause), including zero for preflight and n for final view. Count means
previous actions acknowledged successful by gh, not proof the failing action had no remote effect.
Even create returning Err can have created the issue before response failure; recovery is not a
retry/idempotency guarantee.

## Minimal profiles and failure order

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
