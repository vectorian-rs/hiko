# extensions outcome matrix

**Proposal, not implemented.** See [scope and notation](index.md),
[rules](rules.md), [native boundaries](boundaries.md) and [checks](checks.md).
Baseline: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`.

## Hash.Blake3

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Blake3.hash`](../../../libraries/Hash-v0.1.0/modules/Blake3.hml#L4) (function) | `bytes -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinHash.blake3` |

## Http.Client

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Client.get`](../../../libraries/Http-v0.1.0/modules/Client.hml#L4) (function) | `string -> int * (string * string) list * string` | `string -> R<int * (string * string) list * string, Client.error>` | [http](rules-effects.md#http) / [U](checks.md#u) | `BuiltinHttp.get` |
| [`Client.request`](../../../libraries/Http-v0.1.0/modules/Client.hml#L6) (function) | `string * string * (string * string) list * string -> int * (string * string) list * string` | `string * string * (string * string) list * string -> R<int * (string * string) list * string, Client.error>` | [http](rules-effects.md#http) / [U](checks.md#u) | `BuiltinHttp.request` |
| [`Client.request_json`](../../../libraries/Http-v0.1.0/modules/Client.hml#L8) (function) | `string * string * (string * string) list * string -> int * (string * string) list * 'a` | `string * string * (string * string) list * string -> R<int * (string * string) list * Client.json, Client.error>` | [http](rules-effects.md#http) / [U](checks.md#u) | `BuiltinHttp.request_json` |
| [`Client.request_msgpack`](../../../libraries/Http-v0.1.0/modules/Client.hml#L10) (function) | `string * string * (string * string) list * string -> int * (string * string) list * 'a` | `string * string * (string * string) list * string -> R<int * (string * string) list * Client.json, Client.error>` | [http](rules-effects.md#http) / [U](checks.md#u) | `BuiltinHttp.request_msgpack` |
| [`Client.request_bytes`](../../../libraries/Http-v0.1.0/modules/Client.hml#L12) (function) | `string * string * (string * string) list * string -> int * (string * string) list * bytes` | `string * string * (string * string) list * string -> R<int * (string * string) list * bytes, Client.error>` | [http](rules-effects.md#http) / [U](checks.md#u) | `BuiltinHttp.request_bytes` |

## Aws.Config

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Config.config`](../../../extensions/hiko-ext-aws/src/Config.hml#L22) (type) | `type config = aws_config` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `aws_config` |
| [`Config.sso_profile`](../../../extensions/hiko-ext-aws/src/Config.hml#L27) (function) | `string -> aws_config` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `aws_config_sso_profile` |

## Aws.S3

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`S3.client`](../../../extensions/hiko-ext-aws/src/S3.hml#L8) (type) | `type client = aws_s3_client` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `aws_s3_client` |
| [`S3.bucket`](../../../extensions/hiko-ext-aws/src/S3.hml#L11) (type) | `type bucket = string * string * string` | `type bucket = string * O<string> * O<string>` | [service-fields](rules-effects.md#service-fields) / [A](checks.md#a) | — |
| [`S3.client`](../../../extensions/hiko-ext-aws/src/S3.hml#L14) (function) | `aws_config -> aws_s3_client` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `aws_s3_client` |
| [`S3.list_buckets`](../../../extensions/hiko-ext-aws/src/S3.hml#L17) (function) | `aws_s3_client -> ((string * string * string) list, string) Result.result` | `S3.client -> R<S3.bucket list, S3.error>` | [service](rules-effects.md#service) / [A](checks.md#a) | `aws_s3_list_buckets` |

## Aws.SQS

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`SQS.client`](../../../extensions/hiko-ext-aws/src/SQS.hml#L8) (type) | `type client = aws_sqs_client` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `aws_sqs_client` |
| [`SQS.client`](../../../extensions/hiko-ext-aws/src/SQS.hml#L11) (function) | `aws_config -> aws_sqs_client` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `aws_sqs_client` |
| [`SQS.list_queues`](../../../extensions/hiko-ext-aws/src/SQS.hml#L14) (function) | `aws_sqs_client -> (string list, string) Result.result` | `SQS.client -> R<string list, SQS.error>` | [service](rules-effects.md#service) / [A](checks.md#a) | `aws_sqs_list_queues` |

## Aws.CloudWatch

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`CloudWatch.client`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L8) (type) | `type client = aws_cloudwatch_client` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `aws_cloudwatch_client` |
| [`CloudWatch.alarm`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L15) (type) | `type alarm = string * string * string * string * string` | `type alarm = string * string * string * O<string> * O<string>` | [service-fields](rules-effects.md#service-fields) / [A](checks.md#a) | — |
| [`CloudWatch.name`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L17) (function) | `'a * 'b * 'c * 'd * 'e -> 'a` | `CloudWatch.alarm -> string` | [service-fields](rules-effects.md#service-fields) / [A](checks.md#a) | — |
| [`CloudWatch.state`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L18) (function) | `'a * 'b * 'c * 'd * 'e -> 'b` | `CloudWatch.alarm -> string` | [service-fields](rules-effects.md#service-fields) / [A](checks.md#a) | — |
| [`CloudWatch.source`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L19) (function) | `'a * 'b * 'c * 'd * 'e -> 'c` | `CloudWatch.alarm -> string` | [service-fields](rules-effects.md#service-fields) / [A](checks.md#a) | — |
| [`CloudWatch.updated`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L20) (function) | `'a * 'b * 'c * 'd * 'e -> 'd` | `CloudWatch.alarm -> O<string>` | [service-fields](rules-effects.md#service-fields) / [A](checks.md#a) | — |
| [`CloudWatch.reason`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L21) (function) | `'a * 'b * 'c * 'd * 'e -> 'e` | `CloudWatch.alarm -> O<string>` | [service-fields](rules-effects.md#service-fields) / [A](checks.md#a) | — |
| [`CloudWatch.client`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L24) (function) | `aws_config -> aws_cloudwatch_client` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `aws_cloudwatch_client` |
| [`CloudWatch.alarms`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L27) (function) | `aws_cloudwatch_client -> ((string * string * string * string * string) list, string) Result.result` | `CloudWatch.client -> R<CloudWatch.alarm list, CloudWatch.error>` | [service](rules-effects.md#service) / [A](checks.md#a) | `aws_cloudwatch_describe_alarms` |

## Github.Issue

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Issue.repo`](../../../extensions/hiko-ext-github/src/Issue.hml#L8) (type) | `type repo = string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Issue.issue_number`](../../../extensions/hiko-ext-github/src/Issue.hml#L10) (type) | `type issue_number = int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Issue.url`](../../../extensions/hiko-ext-github/src/Issue.hml#L12) (type) | `type url = string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Issue.error`](../../../extensions/hiko-ext-github/src/Issue.hml#L15) (type) | `type error = string` | `module-owned structured error (see boundaries)` | [github](rules-effects.md#github) / [A](checks.md#a) | — |
| [`Issue.result`](../../../extensions/hiko-ext-github/src/Issue.hml#L17) (datatype) | `datatype ('a, 'e) result = Ok of 'a \| Err of 'e` | `removed; use Std.Result.result` | [github-result](rules-effects.md#github-result) / [A](checks.md#a) | — |
| [`Issue.Ok`](../../../extensions/hiko-ext-github/src/Issue.hml#L18) (constructor) | `'a -> ('a, 'b) Issue.result` | `removed; use Std.Result.Ok` | [github-result](rules-effects.md#github-result) / [A](checks.md#a) | — |
| [`Issue.Err`](../../../extensions/hiko-ext-github/src/Issue.hml#L19) (constructor) | `'a -> ('b, 'a) Issue.result` | `removed; use Std.Result.Err` | [github-result](rules-effects.md#github-result) / [A](checks.md#a) | — |
| [`Issue.from_raw`](../../../extensions/hiko-ext-github/src/Issue.hml#L22) (function) | `bool * 'a * 'b -> ('a, 'b) Issue.result` | `source-private or deleted with JSON bridge` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Issue.create`](../../../extensions/hiko-ext-github/src/Issue.hml#L28) (function) | `string -> string -> string -> (string, string) Issue.result` | `Issue.repo -> string -> string -> R<Issue.url, Issue.error>` | [github](rules-effects.md#github) / [A](checks.md#a) | `github_issue_create` |
| [`Issue.view`](../../../extensions/hiko-ext-github/src/Issue.hml#L31) (function) | `string -> int -> (string, string) Issue.result` | `Issue.repo -> Issue.issue_number -> R<string, Issue.error>` | [github](rules-effects.md#github) / [A](checks.md#a) | `github_issue_view` |
| [`Issue.update`](../../../extensions/hiko-ext-github/src/Issue.hml#L37) (function) | `string -> int -> string -> (string, string) Issue.result` | `Issue.repo -> Issue.issue_number -> Issue.update -> R<string, Issue.error>` | [github-update](rules-effects.md#github-update) / [A](checks.md#a) | `github_issue_update` |
| [`Issue.list_open`](../../../extensions/hiko-ext-github/src/Issue.hml#L40) (function) | `string -> (string, string) Issue.result` | `Issue.repo -> R<string, Issue.error>` | [github](rules-effects.md#github) / [A](checks.md#a) | `github_issue_list` |
| [`Issue.action`](../../../extensions/hiko-ext-github/src/Issue.hml#L42) (datatype) | `datatype action = SetTitle of string \| SetBody of string \| AddLabel of string \| RemoveLabel of string \| Close \| Reopen` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Issue.SetTitle`](../../../extensions/hiko-ext-github/src/Issue.hml#L43) (constructor) | `string -> Issue.action` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Issue.SetBody`](../../../extensions/hiko-ext-github/src/Issue.hml#L44) (constructor) | `string -> Issue.action` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Issue.AddLabel`](../../../extensions/hiko-ext-github/src/Issue.hml#L45) (constructor) | `string -> Issue.action` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Issue.RemoveLabel`](../../../extensions/hiko-ext-github/src/Issue.hml#L46) (constructor) | `string -> Issue.action` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Issue.Close`](../../../extensions/hiko-ext-github/src/Issue.hml#L47) (constructor) | `Issue.action` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Issue.Reopen`](../../../extensions/hiko-ext-github/src/Issue.hml#L48) (constructor) | `Issue.action` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Issue.action_json`](../../../extensions/hiko-ext-github/src/Issue.hml#L50) (function) | `Issue.action -> string` | `source-private or deleted with JSON bridge` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Issue.join_actions`](../../../extensions/hiko-ext-github/src/Issue.hml#L59) (function) | `Issue.action list -> string` | `source-private or deleted with JSON bridge` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Issue.update_spec`](../../../extensions/hiko-ext-github/src/Issue.hml#L66) (function) | `Issue.action list -> string` | `Issue.action list -> Issue.update` | [github-update](rules-effects.md#github-update) / [A](checks.md#a) | — |
