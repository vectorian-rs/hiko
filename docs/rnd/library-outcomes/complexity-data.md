# Data and I/O runtime costs

Part of the [runtime complexity model](complexity.md). Read its sizes, additive terms and
[implementation notes](complexity-notes.md) with every row. Unqualified bounds are baseline
costs; proposal targets are not runtime verification. Includes unchanged source-owned exports.

## Std.Bytes

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Bytes.length`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Bytes.hml#L6) (function) | O(1) |
| [`Bytes.to_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Bytes.hml#L8) (function) | O(n) |
| [`Bytes.of_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Bytes.hml#L10) (function) | O(n) |
| [`Bytes.get`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Bytes.hml#L12) (function) | O(1) |
| [`Bytes.slice`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Bytes.hml#L14) (function) | O(1 + L) |

## Std.Date

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Date.Tz`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L6) (constructor) | O(1) |
| [`Date.Dt`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L8) (constructor) | O(1) |
| [`Date.utc`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L10) (value) | O(1) access |
| [`Date.local_timezone`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L12) (function) | O(n + L) + D + X |
| [`Date.timezone_of`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L22) (function) | O(n + L) + D |
| [`Date.fixed_offset`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L32) (function) | O(n + L) + D |
| [`Date.timezone_name`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L34) (function) | O(1) |
| [`Date.utc_now`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L36) (function) | O(n + L) + D + X |
| [`Date.now_in`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L38) (function) | O(n + L) + D + X |
| [`Date.from_instant`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L40) (function) | O(n + L) + D |
| [`Date.to_instant`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L42) (function) | O(n + L) + D |
| [`Date.to_timezone`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L44) (function) | O(n + L) + D |
| [`Date.in_timezone`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L46) (function) | O(n + L) + D |
| [`Date.year`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L48) (function) | O(n + L) + D |
| [`Date.month`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L50) (function) | O(n + L) + D |
| [`Date.day`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L52) (function) | O(n + L) + D |
| [`Date.hour`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L54) (function) | O(n + L) + D |
| [`Date.minute`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L56) (function) | O(n + L) + D |
| [`Date.second`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L58) (function) | O(n + L) + D |
| [`Date.millisecond`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L60) (function) | O(n + L) + D |
| [`Date.weekday`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L62) (function) | O(n + L) + D |
| [`Date.to_rfc9557`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L64) (function) | O(1) |
| [`Date.to_rfc3339`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L66) (function) | O(n + L) + D |
| [`Date.to_rfc2822`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L68) (function) | O(n + L) + D |
| [`Date.format`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L70) (function) | O(n + L) + D |
| [`Date.parse_rfc3339`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L72) (function) | O(n + L) + D |
| [`Date.parse_rfc9557`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Date.hml#L82) (function) | O(n + L) + D |

## Std.Env

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Env.get`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Env.hml#L8) (function) | O(n + L) + B + X |

## Std.Exec

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Exec.run`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Exec.hml#L11) (function) | O(a + n + L) + B + S + X |

## Std.Filesystem

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Filesystem.read_text`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L27) (function) | O(1) + E |
| [`Filesystem.read_bytes`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L29) (function) | O(1) + E |
| [`Filesystem.write_text`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L31) (function) | O(1) + E |
| [`Filesystem.exists`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L33) (function) | O(1) + E |
| [`Filesystem.list_entries`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L35) (function) | O(1) + E |
| [`Filesystem.remove`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L37) (function) | O(1) + E |
| [`Filesystem.create_directory`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L39) (function) | O(1) + E |
| [`Filesystem.is_directory`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L41) (function) | O(1) + E |
| [`Filesystem.is_regular_file`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L43) (function) | O(1) + E |
| [`Filesystem.glob_matches`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L45) (function) | O(1) + E |
| [`Filesystem.walk`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L47) (function) | O(1) + E |
| [`Filesystem.join`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L49) (function) | O(n₁ + n₂) |
| [`Filesystem.run`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Filesystem.hml#L51) (function) | O(1) + C + E |

## Std.Path

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Path.join`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Path.hml#L6) (function) | O(n₁ + n₂) |

## Std.Random

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Random.entropy`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Random.hml#L14) (function) | O(n) + X |
| [`Random.seed`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Random.hml#L16) (function) | O(n) |
| [`Random.bytes`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Random.hml#L18) (function) | O(n) |
| [`Random.int_between`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Random.hml#L20) (function) | O(1) |

## Std.Regex

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Regex.matches`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Regex.hml#L9) (function) | O(p + m·n) + K |
| [`Regex.replace`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Regex.hml#L11) (function) | O(p + m·n² + h·r + L) + K |

## Std.Stdio

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Stdio.print`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Stdio.hml#L13) (function) | O(n + L) + X |
| [`Stdio.println`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Stdio.hml#L15) (function) | O(n + L) + X |
| [`Stdio.eprint`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Stdio.hml#L17) (function) | O(n + L) + X |
| [`Stdio.eprintln`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Stdio.hml#L19) (function) | O(n + L) + X |
| [`Stdio.read_line`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Stdio.hml#L21) (function) | O(n + L) + X |
| [`Stdio.read_stdin`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Stdio.hml#L23) (function) | O(n + L) + X |

## Std.String

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`String.length`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/String.hml#L18) (function) | O(n + L) |
| [`String.byte_length`](https://github.com/vectorian-rs/hiko/blob/e9ce9de4190f70c9b9a17791f7d024f3d2abfb20/libraries/Std-v0.1.0/modules/String.hml#L21) (function) | O(1) |
| [`String.substring`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/String.hml#L20) (function) | O(b + L) |
| [`String.contains`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/String.hml#L22) (function) | O(n + m) |
| [`String.starts_with`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/String.hml#L24) (function) | O(min(n,m)) |
| [`String.ends_with`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/String.hml#L26) (function) | O(min(n,m)) |
| [`String.trim`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/String.hml#L28) (function) | O(n + L) |
| [`String.split`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/String.hml#L30) (function) | O(n + m + p + L) |
| [`String.replace`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/String.hml#L32) (function) | O(n + m + L) |
| [`String.join`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/String.hml#L34) (function) | O(p + L) |
| [`String.upper`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/String.hml#L36) (function) | O(n + L) |
| [`String.lower`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/String.hml#L38) (function) | O(n + L) |

## Std.System

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`System.exit`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/System.hml#L10) (function) | O(1) + S |
| [`System.panic`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/System.hml#L12) (function) | O(n) |

## Std.Testing

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Testing.check`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Testing.hml#L10) (function) | O(1 + n) |
| [`Testing.equal`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Testing.hml#L12) (function) | O(v + n) |
| [`Testing.fail`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Testing.hml#L14) (function) | O(n) |

## Std.Time

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Time.Instant`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L6) (constructor) | O(1) |
| [`Time.Monotonic`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L8) (constructor) | O(1) |
| [`Time.Dur`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L10) (constructor) | O(1) |
| [`Time.now`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L12) (function) | O(1) + X |
| [`Time.monotonic_now`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L14) (function) | O(1) + X |
| [`Time.from_ms`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L16) (function) | O(1) |
| [`Time.from_s`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L18) (function) | O(1) |
| [`Time.to_epoch_ms`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L20) (function) | O(1) |
| [`Time.of_epoch_ms`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L22) (function) | O(1) |
| [`Time.diff`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L24) (function) | O(1) |
| [`Time.shift`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L31) (function) | O(1) |
| [`Time.elapsed`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L33) (function) | O(1) |
| [`Time.to_ms`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L40) (function) | O(1) |
| [`Time.to_s`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L42) (function) | O(1) |
| [`Time.add_duration`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L44) (function) | O(1) |
| [`Time.sub_duration`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L46) (function) | O(1) |
| [`Time.sleep`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Time.hml#L53) (function) | O(1) + S + X |
