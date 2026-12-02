# reporting outcome matrix

**Proposal, not implemented.** See [scope and notation](index.md),
[rules](rules.md), [native boundaries](boundaries.md) and [checks](checks.md).
Baseline: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`.

## Sre.Health

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Health.status`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L9) (datatype) | `datatype status = Healthy \| Warning \| Critical \| Unknown` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Health.Healthy`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L9) (constructor) | `Health.status` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Health.Warning`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L9) (constructor) | `Health.status` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Health.Critical`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L9) (constructor) | `Health.status` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Health.Unknown`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L9) (constructor) | `Health.status` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Health.check`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L12) (type) | `type check = string * status * string * string` | `type check = string * status * O<string> * string` | [health](rules-effects.md#health) / [M](checks.md#m) | — |
| [`Health.status_name`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L14) (function) | `Health.status -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Health.exit_code`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L21) (function) | `Health.status -> int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Health.urgency`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L30) (function) | `Health.status -> int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Health.status_of`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L37) (function) | `'a * 'b * 'c * 'd -> 'b` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Health.has_status`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L40) (function) | `Health.status -> 'a * Health.status * 'b * 'c -> bool` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Health.needs_attention`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L42) (function) | `'a * Health.status * 'b * 'c -> bool` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Health.overall`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L45) (function) | `('a * Health.status * 'b * 'c) list -> Health.status` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Health.count`](../../../libraries/Sre-v0.1.0/modules/Health.hml#L53) (function) | `Health.status -> ('a * Health.status * 'b * 'c) list -> int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |

## Sre.Report

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Report.insert`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L30) (function) | `('a * Health.status * 'b * 'c) * ('a * Health.status * 'b * 'c) list -> ('a * Health.status * 'b * 'c) list` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Report.ordered`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L43) (function) | `('a * Health.status * 'b * 'c) list -> ('a * Health.status * 'b * 'c) list` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Report.repeat`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L50) (function) | `string * int -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | — |
| [`Report.pad_right`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L56) (function) | `int -> string -> string` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinString.length` |
| [`Report.cell`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L60) (function) | `string -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.replace` |
| [`Report.word`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L65) (function) | `string -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.replace` |
| [`Report.wider`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L68) (function) | `int * string -> int` | `source-private` | [private](rules.md#private) / [P](checks.md#p) | `BuiltinString.length` |
| [`Report.summary`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L72) (function) | `string * ('a * Health.status * 'b * 'c) list -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinInt.to_string`, `BuiltinString.join` |
| [`Report.table`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L85) (function) | `(string * Health.status * string * string) list -> string list` | `(string * Health.status * O<string> * string) list -> string list` | [report-table](rules-effects.md#report-table) / [M](checks.md#m) | `BuiltinString.join` |
| [`Report.report`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L108) (function) | `(string * Health.status * string * string -> bool) -> string * (string * Health.status * string * string) list -> Health.status` | `(string * Health.status * O<string> * string -> bool) -> string * (string * Health.status * O<string> * string) list -> R<Health.status, Report.error>` | [report-output](rules-effects.md#report-output) / [M](checks.md#m) | `BuiltinStdio.println` |
| [`Report.print`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L121) (function) | `string * (string * Health.status * string * string) list -> Health.status` | `string * (string * Health.status * O<string> * string) list -> R<Health.status, Report.error>` | [report-output](rules-effects.md#report-output) / [M](checks.md#m) | — |
| [`Report.print_all`](../../../libraries/Sre-v0.1.0/modules/Report.hml#L124) (function) | `string * (string * Health.status * string * string) list -> Health.status` | `string * (string * Health.status * O<string> * string) list -> R<Health.status, Report.error>` | [report-output](rules-effects.md#report-output) / [M](checks.md#m) | — |

## Sre.CloudWatchAlarms

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`CloudWatchAlarms.status`](../../../libraries/Sre-v0.1.0/modules/CloudWatchAlarms.hml#L16) (function) | `string -> Health.status` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`CloudWatchAlarms.to_check`](../../../libraries/Sre-v0.1.0/modules/CloudWatchAlarms.hml#L22) (function) | `'a * string * string * 'b * string -> 'a * Health.status * 'b * string` | `CloudWatch.alarm -> Health.check` | [health](rules-effects.md#health) / [M](checks.md#m) | — |
| [`CloudWatchAlarms.checks`](../../../libraries/Sre-v0.1.0/modules/CloudWatchAlarms.hml#L31) (function) | `aws_cloudwatch_client -> ((string * Health.status * string * string) list, string) Result.result` | `CloudWatch.client -> R<Health.check list, CloudWatch.error>` | [service](rules-effects.md#service) / [A](checks.md#a) | — |
