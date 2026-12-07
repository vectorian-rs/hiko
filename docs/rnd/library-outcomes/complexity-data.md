# Data and I/O runtime costs

Part of the [runtime complexity model](complexity.md). Read its sizes, additive terms and
[implementation notes](complexity-notes.md) with every row. Unqualified bounds are baseline
costs; proposal targets are not runtime verification. Includes unchanged source-owned exports.

## Std.Bytes

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Bytes.length`](../../../libraries/Std-v0.1.0/modules/Bytes.hml#L6) (function) | O(1) |
| [`Bytes.to_string`](../../../libraries/Std-v0.1.0/modules/Bytes.hml#L8) (function) | O(n) |
| [`Bytes.of_string`](../../../libraries/Std-v0.1.0/modules/Bytes.hml#L10) (function) | O(n) |
| [`Bytes.get`](../../../libraries/Std-v0.1.0/modules/Bytes.hml#L12) (function) | O(1) |
| [`Bytes.slice`](../../../libraries/Std-v0.1.0/modules/Bytes.hml#L14) (function) | O(1 + L) |

## Std.Date

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Date.Tz`](../../../libraries/Std-v0.1.0/modules/Date.hml#L6) (constructor) | O(1) |
| [`Date.Dt`](../../../libraries/Std-v0.1.0/modules/Date.hml#L8) (constructor) | O(1) |
| [`Date.utc`](../../../libraries/Std-v0.1.0/modules/Date.hml#L10) (value) | O(1) access |
| [`Date.local_timezone`](../../../libraries/Std-v0.1.0/modules/Date.hml#L12) (function) | O(n + L) + D + X |
| [`Date.timezone_of`](../../../libraries/Std-v0.1.0/modules/Date.hml#L22) (function) | O(n + L) + D |
| [`Date.fixed_offset`](../../../libraries/Std-v0.1.0/modules/Date.hml#L32) (function) | O(n + L) + D |
| [`Date.timezone_name`](../../../libraries/Std-v0.1.0/modules/Date.hml#L34) (function) | O(1) |
| [`Date.utc_now`](../../../libraries/Std-v0.1.0/modules/Date.hml#L36) (function) | O(n + L) + D + X |
| [`Date.now_in`](../../../libraries/Std-v0.1.0/modules/Date.hml#L38) (function) | O(n + L) + D + X |
| [`Date.from_instant`](../../../libraries/Std-v0.1.0/modules/Date.hml#L40) (function) | O(n + L) + D |
| [`Date.to_instant`](../../../libraries/Std-v0.1.0/modules/Date.hml#L42) (function) | O(n + L) + D |
| [`Date.to_timezone`](../../../libraries/Std-v0.1.0/modules/Date.hml#L44) (function) | O(n + L) + D |
| [`Date.in_timezone`](../../../libraries/Std-v0.1.0/modules/Date.hml#L46) (function) | O(n + L) + D |
| [`Date.year`](../../../libraries/Std-v0.1.0/modules/Date.hml#L48) (function) | O(n + L) + D |
| [`Date.month`](../../../libraries/Std-v0.1.0/modules/Date.hml#L50) (function) | O(n + L) + D |
| [`Date.day`](../../../libraries/Std-v0.1.0/modules/Date.hml#L52) (function) | O(n + L) + D |
| [`Date.hour`](../../../libraries/Std-v0.1.0/modules/Date.hml#L54) (function) | O(n + L) + D |
| [`Date.minute`](../../../libraries/Std-v0.1.0/modules/Date.hml#L56) (function) | O(n + L) + D |
| [`Date.second`](../../../libraries/Std-v0.1.0/modules/Date.hml#L58) (function) | O(n + L) + D |
| [`Date.millisecond`](../../../libraries/Std-v0.1.0/modules/Date.hml#L60) (function) | O(n + L) + D |
| [`Date.weekday`](../../../libraries/Std-v0.1.0/modules/Date.hml#L62) (function) | O(n + L) + D |
| [`Date.to_rfc9557`](../../../libraries/Std-v0.1.0/modules/Date.hml#L64) (function) | O(1) |
| [`Date.to_rfc3339`](../../../libraries/Std-v0.1.0/modules/Date.hml#L66) (function) | O(n + L) + D |
| [`Date.to_rfc2822`](../../../libraries/Std-v0.1.0/modules/Date.hml#L68) (function) | O(n + L) + D |
| [`Date.format`](../../../libraries/Std-v0.1.0/modules/Date.hml#L70) (function) | O(n + L) + D |
| [`Date.parse_rfc3339`](../../../libraries/Std-v0.1.0/modules/Date.hml#L72) (function) | O(n + L) + D |
| [`Date.parse_rfc9557`](../../../libraries/Std-v0.1.0/modules/Date.hml#L82) (function) | O(n + L) + D |

## Std.Env

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Env.get`](../../../libraries/Std-v0.1.0/modules/Env.hml#L8) (function) | O(n + L) + B + X |

## Std.Exec

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Exec.run`](../../../libraries/Std-v0.1.0/modules/Exec.hml#L11) (function) | O(a + n + L) + B + S + X |

## Std.Filesystem

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Filesystem.read_text`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L27) (function) | O(1) + E |
| [`Filesystem.read_bytes`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L29) (function) | O(1) + E |
| [`Filesystem.write_text`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L31) (function) | O(1) + E |
| [`Filesystem.exists`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L33) (function) | O(1) + E |
| [`Filesystem.list_entries`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L35) (function) | O(1) + E |
| [`Filesystem.remove`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L37) (function) | O(1) + E |
| [`Filesystem.create_directory`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L39) (function) | O(1) + E |
| [`Filesystem.is_directory`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L41) (function) | O(1) + E |
| [`Filesystem.is_regular_file`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L43) (function) | O(1) + E |
| [`Filesystem.glob_matches`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L45) (function) | O(1) + E |
| [`Filesystem.walk`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L47) (function) | O(1) + E |
| [`Filesystem.join`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L49) (function) | O(n₁ + n₂) |
| [`Filesystem.run`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L51) (function) | O(1) + C + E |

## Std.Path

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Path.join`](../../../libraries/Std-v0.1.0/modules/Path.hml#L6) (function) | O(n₁ + n₂) |

## Std.Random

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Random.entropy`](../../../libraries/Std-v0.1.0/modules/Random.hml#L14) (function) | O(n) + X |
| [`Random.seed`](../../../libraries/Std-v0.1.0/modules/Random.hml#L16) (function) | O(n) |
| [`Random.bytes`](../../../libraries/Std-v0.1.0/modules/Random.hml#L18) (function) | O(n) |
| [`Random.int_between`](../../../libraries/Std-v0.1.0/modules/Random.hml#L20) (function) | O(1) |

## Std.Regex

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Regex.matches`](../../../libraries/Std-v0.1.0/modules/Regex.hml#L9) (function) | O(p + m·n) + K |
| [`Regex.replace`](../../../libraries/Std-v0.1.0/modules/Regex.hml#L11) (function) | O(p + m·n² + h·r + L) + K |

## Std.Stdio

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Stdio.print`](../../../libraries/Std-v0.1.0/modules/Stdio.hml#L13) (function) | O(n + L) + X |
| [`Stdio.println`](../../../libraries/Std-v0.1.0/modules/Stdio.hml#L15) (function) | O(n + L) + X |
| [`Stdio.eprint`](../../../libraries/Std-v0.1.0/modules/Stdio.hml#L17) (function) | O(n + L) + X |
| [`Stdio.eprintln`](../../../libraries/Std-v0.1.0/modules/Stdio.hml#L19) (function) | O(n + L) + X |
| [`Stdio.read_line`](../../../libraries/Std-v0.1.0/modules/Stdio.hml#L21) (function) | O(n + L) + X |
| [`Stdio.read_stdin`](../../../libraries/Std-v0.1.0/modules/Stdio.hml#L23) (function) | O(n + L) + X |

## Std.String

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`String.length`](../../../libraries/Std-v0.1.0/modules/String.hml#L19) (function) | O(n + L) |
| [`String.byte_length`](../../../libraries/Std-v0.1.0/modules/String.hml#L21) (function) | O(1) |
| [`String.substring`](../../../libraries/Std-v0.1.0/modules/String.hml#L23) (function) | O(b + L) |
| [`String.contains`](../../../libraries/Std-v0.1.0/modules/String.hml#L25) (function) | O(n + m) |
| [`String.starts_with`](../../../libraries/Std-v0.1.0/modules/String.hml#L27) (function) | O(min(n,m)) |
| [`String.ends_with`](../../../libraries/Std-v0.1.0/modules/String.hml#L29) (function) | O(min(n,m)) |
| [`String.trim`](../../../libraries/Std-v0.1.0/modules/String.hml#L31) (function) | O(n + L) |
| [`String.split`](../../../libraries/Std-v0.1.0/modules/String.hml#L33) (function) | O(n + m + p + L) |
| [`String.replace`](../../../libraries/Std-v0.1.0/modules/String.hml#L35) (function) | O(n + m + L) |
| [`String.join`](../../../libraries/Std-v0.1.0/modules/String.hml#L37) (function) | O(p + L) |
| [`String.upper`](../../../libraries/Std-v0.1.0/modules/String.hml#L39) (function) | O(n + L) |
| [`String.lower`](../../../libraries/Std-v0.1.0/modules/String.hml#L41) (function) | O(n + L) |

## Std.System

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`System.exit`](../../../libraries/Std-v0.1.0/modules/System.hml#L10) (function) | O(1) + S |
| [`System.panic`](../../../libraries/Std-v0.1.0/modules/System.hml#L12) (function) | O(n) |

## Std.Testing

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Testing.check`](../../../libraries/Std-v0.1.0/modules/Testing.hml#L10) (function) | O(1 + n) |
| [`Testing.equal`](../../../libraries/Std-v0.1.0/modules/Testing.hml#L12) (function) | O(v + n) |
| [`Testing.fail`](../../../libraries/Std-v0.1.0/modules/Testing.hml#L14) (function) | O(n) |

## Std.Time

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Time.Instant`](../../../libraries/Std-v0.1.0/modules/Time.hml#L6) (constructor) | O(1) |
| [`Time.Monotonic`](../../../libraries/Std-v0.1.0/modules/Time.hml#L8) (constructor) | O(1) |
| [`Time.Dur`](../../../libraries/Std-v0.1.0/modules/Time.hml#L10) (constructor) | O(1) |
| [`Time.now`](../../../libraries/Std-v0.1.0/modules/Time.hml#L12) (function) | O(1) + X |
| [`Time.monotonic_now`](../../../libraries/Std-v0.1.0/modules/Time.hml#L14) (function) | O(1) + X |
| [`Time.from_ms`](../../../libraries/Std-v0.1.0/modules/Time.hml#L16) (function) | O(1) |
| [`Time.from_s`](../../../libraries/Std-v0.1.0/modules/Time.hml#L18) (function) | O(1) |
| [`Time.to_epoch_ms`](../../../libraries/Std-v0.1.0/modules/Time.hml#L20) (function) | O(1) |
| [`Time.of_epoch_ms`](../../../libraries/Std-v0.1.0/modules/Time.hml#L22) (function) | O(1) |
| [`Time.diff`](../../../libraries/Std-v0.1.0/modules/Time.hml#L24) (function) | O(1) |
| [`Time.shift`](../../../libraries/Std-v0.1.0/modules/Time.hml#L31) (function) | O(1) |
| [`Time.elapsed`](../../../libraries/Std-v0.1.0/modules/Time.hml#L33) (function) | O(1) |
| [`Time.to_ms`](../../../libraries/Std-v0.1.0/modules/Time.hml#L40) (function) | O(1) |
| [`Time.to_s`](../../../libraries/Std-v0.1.0/modules/Time.hml#L42) (function) | O(1) |
| [`Time.add_duration`](../../../libraries/Std-v0.1.0/modules/Time.hml#L44) (function) | O(1) |
| [`Time.sub_duration`](../../../libraries/Std-v0.1.0/modules/Time.hml#L46) (function) | O(1) |
| [`Time.sleep`](../../../libraries/Std-v0.1.0/modules/Time.hml#L53) (function) | O(1) + S + X |
