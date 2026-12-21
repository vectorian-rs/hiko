# Extension and reporting outcome matrix

Part of the [#272 proposal](index.md). Only changed exports are listed; every
unlisted export keeps its baseline signature and behavior ([keep](rules.md#keep)).
Runtime Big-O annotations for **all** functions, including unchanged ones, are in the
[cost catalogs](complexity.md#catalogs).

## Http.Client

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Client.get`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Http-v0.1.0/modules/Client.hml#L4) | `string -> int * (string * string) list * string` | `string -> R<int * (string * string) list * string, Client.error>` | [http](rules.md#http) / [U](checks.md#u) | `BuiltinHttp.get` |
| [`Client.request`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Http-v0.1.0/modules/Client.hml#L6) | `string * string * (string * string) list * string -> int * (string * string) list * string` | `string * string * (string * string) list * string -> R<int * (string * string) list * string, Client.error>` | [http](rules.md#http) / [U](checks.md#u) | `BuiltinHttp.request` |
| [`Client.request_json`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Http-v0.1.0/modules/Client.hml#L8) | `string * string * (string * string) list * string -> int * (string * string) list * 'a` | `string * string * (string * string) list * string -> R<int * (string * string) list * Client.json, Client.error>` | [http](rules.md#http) / [U](checks.md#u) | `BuiltinHttp.request_json` |
| [`Client.request_msgpack`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Http-v0.1.0/modules/Client.hml#L10) | `string * string * (string * string) list * string -> int * (string * string) list * 'a` | `string * string * (string * string) list * string -> R<int * (string * string) list * Client.json, Client.error>` | [http](rules.md#http) / [U](checks.md#u) | `BuiltinHttp.request_msgpack` |
| [`Client.request_bytes`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Http-v0.1.0/modules/Client.hml#L12) | `string * string * (string * string) list * string -> int * (string * string) list * bytes` | `string * string * (string * string) list * string -> R<int * (string * string) list * bytes, Client.error>` | [http](rules.md#http) / [U](checks.md#u) | `BuiltinHttp.request_bytes` |

## Aws.S3

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`S3.bucket`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-aws/src/S3.hml#L11) (type) | `type bucket = string * string * string` | `type bucket = string * O<string> * O<string>` | [service-fields](rules.md#service-fields) / [A](checks.md#a) | — |
| [`S3.list_buckets`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-aws/src/S3.hml#L17) | `aws_s3_client -> ((string * string * string) list, string) Result.result` | `S3.client -> R<S3.bucket list, S3.error>` | [service](rules.md#service) / [A](checks.md#a) | `aws_s3_list_buckets` |

## Aws.SQS

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`SQS.list_queues`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-aws/src/SQS.hml#L14) | `aws_sqs_client -> (string list, string) Result.result` | `SQS.client -> R<string list, SQS.error>` | [service](rules.md#service) / [A](checks.md#a) | `aws_sqs_list_queues` |

## Aws.CloudWatch

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`CloudWatch.alarm`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-aws/src/CloudWatch.hml#L15) (type) | `type alarm = string * string * string * string * string` | `type alarm = string * string * string * O<string> * O<string>` | [service-fields](rules.md#service-fields) / [A](checks.md#a) | — |
| [`CloudWatch.name`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-aws/src/CloudWatch.hml#L17) | `'a * 'b * 'c * 'd * 'e -> 'a` | `CloudWatch.alarm -> string` | [service-fields](rules.md#service-fields) / [A](checks.md#a) | — |
| [`CloudWatch.state`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-aws/src/CloudWatch.hml#L18) | `'a * 'b * 'c * 'd * 'e -> 'b` | `CloudWatch.alarm -> string` | [service-fields](rules.md#service-fields) / [A](checks.md#a) | — |
| [`CloudWatch.source`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-aws/src/CloudWatch.hml#L19) | `'a * 'b * 'c * 'd * 'e -> 'c` | `CloudWatch.alarm -> string` | [service-fields](rules.md#service-fields) / [A](checks.md#a) | — |
| [`CloudWatch.updated`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-aws/src/CloudWatch.hml#L20) | `'a * 'b * 'c * 'd * 'e -> 'd` | `CloudWatch.alarm -> O<string>` | [service-fields](rules.md#service-fields) / [A](checks.md#a) | — |
| [`CloudWatch.reason`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-aws/src/CloudWatch.hml#L21) | `'a * 'b * 'c * 'd * 'e -> 'e` | `CloudWatch.alarm -> O<string>` | [service-fields](rules.md#service-fields) / [A](checks.md#a) | — |
| [`CloudWatch.alarms`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-aws/src/CloudWatch.hml#L27) | `aws_cloudwatch_client -> ((string * string * string * string * string) list, string) Result.result` | `CloudWatch.client -> R<CloudWatch.alarm list, CloudWatch.error>` | [service](rules.md#service) / [A](checks.md#a) | `aws_cloudwatch_describe_alarms` |

## Github.Issue

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Issue.error`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-github/src/Issue.hml#L15) (type) | `type error = string` | `module-owned structured error (see boundaries)` | [github](rules.md#github) / [A](checks.md#a) | — |
| [`Issue.result`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-github/src/Issue.hml#L17) (datatype) | `datatype ('a, 'e) result = Ok of 'a \| Err of 'e` | `removed; use Std.Result.result` | [github-result](rules.md#github-result) / [A](checks.md#a) | — |
| [`Issue.Ok`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-github/src/Issue.hml#L18) (constructor) | `'a -> ('a, 'b) Issue.result` | `removed; use Std.Result.Ok` | [github-result](rules.md#github-result) / [A](checks.md#a) | — |
| [`Issue.Err`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-github/src/Issue.hml#L19) (constructor) | `'a -> ('b, 'a) Issue.result` | `removed; use Std.Result.Err` | [github-result](rules.md#github-result) / [A](checks.md#a) | — |
| [`Issue.from_raw`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-github/src/Issue.hml#L22) | `bool * 'a * 'b -> ('a, 'b) Issue.result` | `source-private or deleted with JSON bridge` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Issue.create`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-github/src/Issue.hml#L28) | `string -> string -> string -> (string, string) Issue.result` | `Issue.repo -> string -> string -> R<Issue.url, Issue.error>` | [github](rules.md#github) / [A](checks.md#a) | `github_issue_create` |
| [`Issue.view`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-github/src/Issue.hml#L31) | `string -> int -> (string, string) Issue.result` | `Issue.repo -> Issue.issue_number -> R<string, Issue.error>` | [github](rules.md#github) / [A](checks.md#a) | `github_issue_view` |
| [`Issue.update`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-github/src/Issue.hml#L37) | `string -> int -> string -> (string, string) Issue.result` | `Issue.repo -> Issue.issue_number -> Issue.update -> R<string, Issue.error>` | [github-update](rules.md#github-update) / [A](checks.md#a) | `github_issue_update` |
| [`Issue.list_open`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-github/src/Issue.hml#L40) | `string -> (string, string) Issue.result` | `Issue.repo -> R<string, Issue.error>` | [github](rules.md#github) / [A](checks.md#a) | `github_issue_list` |
| [`Issue.action_json`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-github/src/Issue.hml#L50) | `Issue.action -> string` | `source-private or deleted with JSON bridge` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Issue.join_actions`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-github/src/Issue.hml#L59) | `Issue.action list -> string` | `source-private or deleted with JSON bridge` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Issue.update_spec`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/extensions/hiko-ext-github/src/Issue.hml#L66) | `Issue.action list -> string` | `Issue.action list -> Issue.update` | [github-update](rules.md#github-update) / [A](checks.md#a) | — |

## Sre.Health

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Health.check`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Sre-v0.1.0/modules/Health.hml#L12) (type) | `type check = string * status * string * string` | `type check = string * status * O<string> * string` | [health](rules.md#health) / [M](checks.md#m) | — |

## Sre.Report

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`Report.insert`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Sre-v0.1.0/modules/Report.hml#L30) | `('a * Health.status * 'b * 'c) * ('a * Health.status * 'b * 'c) list -> ('a * Health.status * 'b * 'c) list` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Report.repeat`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Sre-v0.1.0/modules/Report.hml#L50) | `string * int -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Report.pad_right`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Sre-v0.1.0/modules/Report.hml#L56) | `int -> string -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinString.length` |
| [`Report.wider`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Sre-v0.1.0/modules/Report.hml#L68) | `int * string -> int` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinString.length` |
| [`Report.table`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Sre-v0.1.0/modules/Report.hml#L85) | `(string * Health.status * string * string) list -> string list` | `(string * Health.status * O<string> * string) list -> string list` | [report-table](rules.md#report-table) / [M](checks.md#m) | `BuiltinString.join` |
| [`Report.report`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Sre-v0.1.0/modules/Report.hml#L108) | `(string * Health.status * string * string -> bool) -> string * (string * Health.status * string * string) list -> Health.status` | `(string * Health.status * O<string> * string -> bool) -> string * (string * Health.status * O<string> * string) list -> R<Health.status, Report.error>` | [report-output](rules.md#report-output) / [M](checks.md#m) | `BuiltinStdio.println` |
| [`Report.print`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Sre-v0.1.0/modules/Report.hml#L121) | `string * (string * Health.status * string * string) list -> Health.status` | `string * (string * Health.status * O<string> * string) list -> R<Health.status, Report.error>` | [report-output](rules.md#report-output) / [M](checks.md#m) | — |
| [`Report.print_all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Sre-v0.1.0/modules/Report.hml#L124) | `string * (string * Health.status * string * string) list -> Health.status` | `string * (string * Health.status * O<string> * string) list -> R<Health.status, Report.error>` | [report-output](rules.md#report-output) / [M](checks.md#m) | — |

## Sre.CloudWatchAlarms

| Export | Baseline | Proposed | Rule / cases | Direct native references |
|---|---|---|---|---|
| [`CloudWatchAlarms.to_check`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Sre-v0.1.0/modules/CloudWatchAlarms.hml#L22) | `'a * string * string * 'b * string -> 'a * Health.status * 'b * string` | `CloudWatch.alarm -> Health.check` | [health](rules.md#health) / [M](checks.md#m) | — |
| [`CloudWatchAlarms.checks`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Sre-v0.1.0/modules/CloudWatchAlarms.hml#L31) | `aws_cloudwatch_client -> ((string * Health.status * string * string) list, string) Result.result` | `CloudWatch.client -> R<Health.check list, CloudWatch.error>` | [service](rules.md#service) / [A](checks.md#a) | — |

No existing export changes in: Hash.Blake3, Aws.Config. New declarations are listed in the
[index](index.md#new-declarations).
