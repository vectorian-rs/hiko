# Services and reporting runtime costs

Part of the [runtime complexity model](complexity.md). Read its sizes, additive terms and
[implementation notes](complexity-notes.md) with every row. Unqualified bounds are baseline
costs; proposal targets are not runtime verification. Includes unchanged source-owned exports.

## Aws.CloudWatch

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`CloudWatch.name`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L17) (function) | O(1) |
| [`CloudWatch.state`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L18) (function) | O(1) |
| [`CloudWatch.source`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L19) (function) | O(1) |
| [`CloudWatch.updated`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L20) (function) | O(1) |
| [`CloudWatch.reason`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L21) (function) | O(1) |
| [`CloudWatch.client`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L24) (function) | O(1) |
| [`CloudWatch.alarms`](../../../extensions/hiko-ext-aws/src/CloudWatch.hml#L27) (function) | O(n + L) + B + S + X |

## Aws.Config

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Config.sso_profile`](../../../extensions/hiko-ext-aws/src/Config.hml#L27) (function) | O(n) |

## Aws.S3

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`S3.client`](../../../extensions/hiko-ext-aws/src/S3.hml#L14) (function) | O(1) |
| [`S3.list_buckets`](../../../extensions/hiko-ext-aws/src/S3.hml#L17) (function) | O(n + L) + B + S + X |

## Aws.SQS

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`SQS.client`](../../../extensions/hiko-ext-aws/src/SQS.hml#L11) (function) | O(1) |
| [`SQS.list_queues`](../../../extensions/hiko-ext-aws/src/SQS.hml#L14) (function) | O(n + L) + B + S + X |

## Github.Issue

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Issue.Ok`](../../../extensions/hiko-ext-github/src/Issue.hml#L18) (constructor) | O(1) |
| [`Issue.Err`](../../../extensions/hiko-ext-github/src/Issue.hml#L19) (constructor) | O(1) |
| [`Issue.from_raw`](../../../extensions/hiko-ext-github/src/Issue.hml#L22) (function) | O(1) |
| [`Issue.create`](../../../extensions/hiko-ext-github/src/Issue.hml#L28) (function) | O(n + L) + B + X |
| [`Issue.view`](../../../extensions/hiko-ext-github/src/Issue.hml#L31) (function) | O(n + L) + B + X |
| [`Issue.update`](../../../extensions/hiko-ext-github/src/Issue.hml#L37) (function) | B: O(n + L) + J + B + X; P: target O(a + n + L) + B + X |
| [`Issue.list_open`](../../../extensions/hiko-ext-github/src/Issue.hml#L40) (function) | O(n + L) + B + X |
| [`Issue.SetTitle`](../../../extensions/hiko-ext-github/src/Issue.hml#L43) (constructor) | O(1) |
| [`Issue.SetBody`](../../../extensions/hiko-ext-github/src/Issue.hml#L44) (constructor) | O(1) |
| [`Issue.AddLabel`](../../../extensions/hiko-ext-github/src/Issue.hml#L45) (constructor) | O(1) |
| [`Issue.RemoveLabel`](../../../extensions/hiko-ext-github/src/Issue.hml#L46) (constructor) | O(1) |
| [`Issue.Close`](../../../extensions/hiko-ext-github/src/Issue.hml#L47) (constructor) | O(1) |
| [`Issue.Reopen`](../../../extensions/hiko-ext-github/src/Issue.hml#L48) (constructor) | O(1) |
| [`Issue.action_json`](../../../extensions/hiko-ext-github/src/Issue.hml#L50) (function) | O(1 + n) |
| [`Issue.join_actions`](../../../extensions/hiko-ext-github/src/Issue.hml#L59) (function) | O(a·(n + 1)) |
| [`Issue.update_spec`](../../../extensions/hiko-ext-github/src/Issue.hml#L66) (function) | B: O(a·(n + 1)); P: target O(1) sharing action list |

## Hash.Blake3

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Blake3.hash`](../../../libraries/Hash-v0.1.0/modules/Blake3.hml#L4) (function) | O(n) |

## Http.Client

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Client.get`](../../../libraries/Http-v0.1.0/modules/Client.hml#L4) (function) | O(a + n + L) + B + S + X |
| [`Client.request`](../../../libraries/Http-v0.1.0/modules/Client.hml#L6) (function) | O(a + n + L) + B + S + X |
| [`Client.request_json`](../../../libraries/Http-v0.1.0/modules/Client.hml#L8) (function) | O(a + n + L) + B + S + X |
| [`Client.request_msgpack`](../../../libraries/Http-v0.1.0/modules/Client.hml#L10) (function) | O(a + n + L) + B + S + X |
| [`Client.request_bytes`](../../../libraries/Http-v0.1.0/modules/Client.hml#L12) (function) | O(a + n + L) + B + S + X |

## Sre.CloudWatchAlarms

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`CloudWatchAlarms.status`](../../../libraries/Sre-v0.1.0/modules/CloudWatchAlarms.hml#L16) (function) | O(1) |
| [`CloudWatchAlarms.to_check`](../../../libraries/Sre-v0.1.0/modules/CloudWatchAlarms.hml#L22) (function) | O(1 + L) |
| [`CloudWatchAlarms.checks`](../../../libraries/Sre-v0.1.0/modules/CloudWatchAlarms.hml#L31) (function) | O(n + L) + B + S + X |

## Sre.Health

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Health.Healthy`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L9) (constructor) | O(1) |
| [`Health.Warning`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L9) (constructor) | O(1) |
| [`Health.Critical`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L9) (constructor) | O(1) |
| [`Health.Unknown`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L9) (constructor) | O(1) |
| [`Health.status_name`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L14) (function) | O(1) |
| [`Health.exit_code`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L21) (function) | O(1) |
| [`Health.urgency`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L30) (function) | O(1) |
| [`Health.status_of`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L37) (function) | O(1) |
| [`Health.has_status`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L40) (function) | O(1) |
| [`Health.needs_attention`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L42) (function) | O(1) |
| [`Health.overall`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L45) (function) | O(n) |
| [`Health.count`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L53) (function) | O(n) |

## Sre.Report

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Report.insert`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L30) (function) | O(n) |
| [`Report.ordered`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L43) (function) | O(n) |
| [`Report.repeat`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L50) (function) | O(1 + L + log(w + 1)) |
| [`Report.pad_right`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L56) (function) | O(n + w) |
| [`Report.cell`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L60) (function) | O(n + L) |
| [`Report.word`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L65) (function) | O(n + L) |
| [`Report.wider`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L68) (function) | O(n) |
| [`Report.summary`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L72) (function) | O(n + L) |
| [`Report.table`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L85) (function) | O(n + t + L) |
| [`Report.report`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L108) (function) | O(n + t + L) + C + X |
| [`Report.print`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L121) (function) | O(n + t + L) + X |
| [`Report.print_all`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L124) (function) | O(n + t + L) + X |
