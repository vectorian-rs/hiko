# Hiko Error Handling

## Overview

Hiko uses `Std.Result` for recoverable failure.

```sml
datatype Result(a, e) =
    Ok of a
  | Err of e
```

This is the standard error-handling model for library and application code.
Hiko does not use exceptions as the primary recoverable-error mechanism.

The intended rule is:

- recoverable failures return `Result(a, Error)` (with `import Std.Result (type Result)`)
- each library defines its own `datatype Error = ...`
- higher-level libraries wrap lower-level errors with more context
- boundary code decides how errors are rendered to users

Algebraic effects should not replace this model for ordinary recoverable
failures. The preferred direction is: effects express required capabilities or
host/provider operations, while those operations return `Result` when failure is
an expected outcome. See [`effects-design.md`](../rnd/effects-design.md) for the
capability-oriented effect design direction.

## Library-Owned Error Types

Each library should define its own error type close to the API that returns it.

```sml
import Std.Json
import Std.Result (type Result)

val parse : String -> Result(Json.Json, Json.Error) = Json.parse
```

This keeps failure modes explicit in types and avoids one giant global error type.

## Wrapping Lower-Level Errors

Higher-level libraries should wrap errors from lower-level libraries instead of
erasing them to strings.

```sml
import Std.Filesystem
import Std.Json
import Std.Result

structure Config = struct
  datatype Error =
      ReadFile of String * Filesystem.Error
    | ParseFile of String * Json.Error

  fun load path =
    Filesystem.run (fn () => Filesystem.read_text path)
    |> Result.map_err (fn err => ReadFile (path, err))
    |> Result.bind (fn text =>
         Json.parse text |> Result.map_err (fn err => ParseFile (path, err)))
end
```

This is the standard layering pattern:

- leaf libraries define local errors
- callers add operation context
- apps widen to umbrella error types only when they need to

## Context Without Printing

Libraries should usually add context, but they should not usually print.

These are different concerns:

- adding context is pure data construction
- rendering or printing is I/O

For example, this is good:

```sml
datatype Error =
    ReadFile of String * Filesystem.Error
  | ParseFile of String * Json.Error
```

This is not a good library boundary:

```sml
datatype Error =
    Error of String
```

unless the library is already at the outermost user-facing boundary.

The goal is to preserve enough structure for the caller to decide how much detail
to show.

## Rendering Errors

Most libraries should not print or log their own errors. They should return
structured errors and let callers decide how to present them.

The usual pattern is:

```sml
fun render_config_error err =
  case err of
    Config.ReadFile (path, Filesystem.Io Filesystem.PermissionDenied) =>
      "permission denied: could not open " ^ path
  | Config.ReadFile (path, Filesystem.Io Filesystem.NotFound) =>
      "config file not found: " ^ path
  | Config.ReadFile (path, Filesystem.InvalidUtf8 _) =>
      "config file is not valid UTF-8: " ^ path
  | Config.ReadFile (path, _) =>
      "could not read config file: " ^ path
  | Config.ParseFile (path, Json.InvalidSyntax _) =>
      "invalid config syntax in " ^ path
  | Config.ParseFile (path, _) =>
      "could not parse config file: " ^ path
```

Then the boundary code decides what to do:

```sml
case Config.load "config.json" of
    Result.Ok cfg => run cfg
  | Result.Err err => println (render_config_error err)
```

A library may provide a pure helper like `to_string : error -> string`, but it
should still avoid printing as a side effect.

## Absence and invalid arguments

Use `Std.Option` for normal absence. `List.nth index xs`, `List.last xs` and
`List.find predicate xs` return `Option.None` when there is no element.
`List.nth`, `List.take` and `List.drop` take a Natural index or count. Validate
signed inputs at the boundary with `Natural.of_int`. Taking or dropping more
than the length is valid: the result is the available prefix or empty suffix,
not a Result wrapper. Import `Std.Option` to match lookup results.

`Option.get_or default opt` and `Option.with_default default opt` evaluate
`default` eagerly. `Option.unwrap_or_else (fn () => default) opt` and
`Option.or_else (fn () => fallback_option) opt` call the fallback only on `None`.

The two compose: `Result.map (List.find predicate) result` returns `Ok None`
when a successful list has no match, and leaves an `Err` unchanged.

## Ranges, formatting and JSON

`Bytes.get` takes a Natural index and returns an Option. Slices take a Natural start and count. `Bytes.slice` and `String.substring` require the
entire range to fit and return `Err (InvalidRange {start=..., count=...})`
from their own module. Count bytes for Bytes and Unicode scalars for String.
An empty range at the end is valid. A byte slice can split a UTF-8 scalar.

`Regex.matches` returns `Ok false` for a valid pattern with no match. Both
regex operations report `InvalidPattern` for bad syntax. `Format.format`
reports the scalar index of the percent sign for an unknown specifier,
missing item or wrong item kind. It reports the number of excess items as
`ExtraItems`. Indices, counts and widths are Natural. `Format.row_with_widths` needs one width per cell.

`Json.parse` reports `Json.InvalidSyntax {line=..., column=...}` and
`Json.to_string` rejects nonfinite numbers. Query parsed values directly:

```sml
import Std.Json
import Std.Result
val selected = Result.bind (Json.get [Json.Key "a.b", Json.Index 0])
                           (Json.parse "{\"a.b\":[null]}")
```

This returns `Ok (Some Json.JNull)`. Missing fields and out-of-bounds indices
return `Ok None`. A key is literal; the last duplicate wins. `Json.Index` takes a Natural. The wrong container gives `WrongKind`, as do `Json.keys` on a
non-object and `Json.length` on a scalar other than a string. String length
here counts UTF-8 bytes. Successful lengths are Natural. Opening a 128th nested container stops the script.

`JsonReader.of_string` creates a shared cursor without validating the whole
input. All operations except creation and idempotent `close` return Results.
End of an object is `Ok None`; end of an array is `Ok false`. A read or
protocol failure closes all aliases. Syntax errors carry a reason and an
absolute byte offset. `finish` validates the suffix and closes; `close`
discards it. Further reads return `Err JsonReader.Closed`.

## Durations and clocks

`Time.from_ms` takes a Natural and returns a duration directly. `Time.to_ms`
and `Time.to_s` return Natural. The duration constructor is private. Conversion
from Natural seconds with `Time.from_s`, addition and shifting return
`Time.Overflow` rather than wrapping. `Time.diff (later, earlier)`,
`Time.elapsed (earlier, later)` and `Time.sub_duration (later, earlier)` return
`Ok None` for reversed arguments, even if subtraction would overflow. Otherwise
they return `Ok (Some duration)` or `Err Time.Overflow`. Every signed millisecond
value is a valid instant. `Time.now ()` reports clock failure rather than
substituting zero; `Time.monotonic_now ()` remains direct. A failed host timer
returns `Time.Timer`, but cancellation and runtime shutdown still stop execution.

## Standard streams

`Stdio.read_line ()` returns `Ok None` at EOF and `Ok (Some "")` for a blank LF
line. Only the final LF is removed, not a preceding CR. `Stdio.read_stdin ()`
returns all remaining text, including `Ok ""` at EOF. `Stdio.InvalidUtf8` gives
the zero-based byte offset within that read. Reads, writes and flushes can
return `Stdio.Io` with an I/O kind, not host text or an OS code. A failed write
may already have emitted a prefix. Output functions return `Ok ()` on success;
they do not print errors or retry failed output. Byte limits remain terminal.

## Logging and reports

`Log.format_line` accepts years 0000 through 9999 in UTC, rounds negative
epoch milliseconds down to whole seconds and reports `Log.InvalidTimestamp`
outside that range. Filtered messages and explicit discard return `Ok ()`
without reading a clock or writing. Enabled logging returns clock, format or
output failures to the caller. A `Log.handle_with` sink returns a Result to
that emit call; the handler still returns the body's own value.

`Report.report`, `Report.print` and `Report.print_all` return the overall health
status on success. A failed summary or table write returns `Err (Report.Output
cause)` immediately. Already written bytes remain visible.

## Calendar dates

Construct dates and zones with `Std.Date` functions, not raw strings. The
representations are private. Parsing invalid RFC text returns `Date.InvalidSyntax`;
lookup and local-zone discovery return `Date.TimezoneUnavailable` if the zone
cannot be obtained. There is no implicit UTC fallback. Fixed offsets are
minutes in −1559..1559 inclusive (otherwise `Date.InvalidOffset`). A valid
`Time.Instant` outside the calendar range returns `Date.OutOfRange`.
Clock failures return `Date.ClockUnavailable` and invalid format patterns
return `Date.InvalidFormat`. Check the Result of construction, conversion
and formatting; field access, `timezone_name` and `to_rfc9557` remain direct.

## Environment and random input

`Env.get` distinguishes `Ok None` (absent), `Ok (Some "")` (present but
empty), and `Ok (Some text)`. After capability checks, an empty name or a
name containing NUL or `=` gives `Err Env.InvalidName`. A value that cannot
be represented as Unicode gives `Err Env.InvalidUnicode` without echoing it.
`Log.from_env name` preserves an Env error in `Log.Environment`. A present
value that does not name a level gives `Log.InvalidLevel`; callers choose
whether to supply a default for missing configuration.

`Random.seed` accepts any bytes. `Random.bytes` and `Random.entropy` take
Natural counts. `Random.int_between` takes a Positive exclusive upper bound;
a bound of one yields zero and advances the state. Seeded draws return
`(value, next_rng)` directly. Only entropy returns a Result: an unavailable
entropy source gives `RandomError.EntropyUnavailable`;
allocation and work limits still stop the script.

## Text from outside the program

A `String` is always valid UTF-8. `Filesystem.read_text` returns
`Err (Filesystem.InvalidUtf8 offset)` for a file that is not. `Bytes.to_string`
reports `Bytes.InvalidUtf8` with the byte offset. Stdio, Exec and HTTP text responses also
report invalid UTF-8 rather than inserting replacement characters. Directory
and glob results reject unrepresentable selected names as a whole. HTTP
response header values stay as Bytes until the caller requests text.

## Result Combinators

`Std.Result` is designed to work naturally with `|>`. `Result.tee` and
`Result.tee_err` take `unit`-returning callbacks; use `bind` or `or_else`
when the callback returns a `Result`.

The most important helpers are:

- `Result.map`
- `Result.map_err`
- `Result.bind` / `Result.and_then`
- `Result.compose`
- `Result.tee` / `Result.tee_err`
- `Result.map2` / `Result.both` / `Result.fanout`
- `Result.all` / `Result.sequence` / `Result.traverse`
- `Result.validate2` / `Result.validate_both` / `Result.validate_fanout`
- `Result.validate_all` / `Result.validate_traverse`
- `Result.apply` / `Result.lift2` / `Result.lift3` / `Result.lift4`
- `Result.flatten`
- `Result.fold`
- `Result.or_else`

In [the configuration example](#wrapping-lower-level-errors), each step maps
its own error into `Config.Error`. The callback to `Result.bind` runs only
when the file read succeeded, so a read error cannot become a parse error.

For a dependent pipeline, give each failure a constructor at the point
where its meaning is known. In this example from
[the Result tests](../../tests/run/test_result.hml), malformed text never
reaches the domain check. A parsed negative number retains its value in
`Domain (Natural.OutOfRange n)`. Reporting runs only on success.

```sml
import Std.Int
import Std.Natural
import Std.Result

datatype CountError = Parse of Int.Error | Domain of Natural.Error

fun count_report text =
  Int.of_string text
  |> Result.map_err Parse
  |> Result.bind (fn n => Natural.of_int n |> Result.map_err Domain)
  |> Result.map (fn n => "count: " ^ Int.to_string (Natural.to_int n))
```

For a fallible lookup, keep absence inside success:
`CloudWatch.alarms client |> Result.map (List.find predicate)` returns
`Ok None` for an empty list or no match. A failed request skips the
predicate and preserves its typed error. [Sre.CloudWatchAlarms](../../libraries/Sre-v0.1.0/modules/CloudWatchAlarms.hml)
adds operation context with `Result.map_err DescribeAlarms`. Only the
[command](../../examples/sre/cloudwatch_alarms.hml) renders that cause as
an UNKNOWN check (exit 3); an empty successful listing stays healthy.

## Keeping Every Error

`bind` stops at the first error, which suits steps that depend on each other.
Independent checks, such as the fields of a request, should report every
error at once. `Result.lift2`, `lift3` and `lift4` apply a curried function to
Results whose errors are lists, and keep the errors of every argument in
argument order. Their output has the same shape, so they nest:

```sml
fun to_customer (id, first, last, email) =
  Result.lift3 make_customer
    (customer_id id)
    (Result.lift2 make_name (first_name first) (last_name last))
    (email_address email)
```

Each check returns `Result.Err [error]` on failure. A check that returns a
single error joins in with `Result.map_err (fn err => [err])`.

## Top-Level Error Types

Applications may define one umbrella error type when they need to combine
failures from several subsystems.

```sml
structure App = struct
  datatype Error =
      ConfigError of Config.Error
    | HttpError of Http.Error
    | DomainError of String
end
```

This is an application boundary concern, not a reason to use a single language-
wide error type.

## What Is Not A Result

Not every failure should be represented as a `Result`.

Examples of failures that are not ordinary HML-level recoverable errors:

- real host allocator or OS out-of-memory conditions
- internal runtime corruption
- fatal host process aborts

These are host/runtime failures, not ordinary library outcomes.

## Fiber Joins

`Std.Fiber.join` follows the same rule: child/process outcomes are recoverable
values, not parent process failure.

```sml
val join : Fiber.T(a) -> Result(a, Fiber.Error)
```

This lets callers distinguish:

- child success
- child/domain failure returned by the child itself
- runtime/process failure such as cancellation or fuel exhaustion

That means joins often produce nested `Result` values:

```sml
val child : Fiber.T(Result(Summary, App.Error)) = ...
val joined : Result(Result(Summary, App.Error), Fiber.Error) =
  Fiber.join child
```

The usual pattern is:

1. lift `Fiber.Error` into your application error type
2. flatten the two `Result` layers

```sml
structure App = struct
  datatype Error =
      Runtime of Fiber.Error
    | S3 of String * Cloud.S3.Error
    | Parquet of String * Data.Parquet.Error
    | Stats of Stats.Error
end

val summary =
  Fiber.spawn (fn () => App.compute_summary bucket key)
  |> Fiber.join
  |> Result.map_err App.Runtime
  |> Result.flatten
```

`Fiber.render_error : Fiber.Error -> String` provides the default human-readable
rendering for process-level failures. Match `Err (Fiber.Child cause)` to
inspect a child failure. `Fiber.ChildError` and the constructors
`Fiber.RuntimeError`, `Fiber.Cancelled`, `Fiber.FuelExhausted`,
`Fiber.AlreadyJoined` and `Fiber.HeapObjectLimitExceeded` alias the native
type and constructors, preserving their payloads. `Fiber.all` rejects more
than 10,000 entries before spawning, with `Err (Fiber.InvalidCount n)`.
`Fiber.all []` returns `Ok []`; `Fiber.any []` returns `Err Fiber.EmptyInput`.
The bulk cap does not apply to `any` or `first`. Caller resource failures
remain terminal.

## Fiber Cancellation

Current `Std.Fiber` cancellation rules are:

- `Fiber.cancel fiber` requests cancellation without joining the child. It
  can wait for cleanup of a running `exec` before returning.
- A blocked child can stop without another slice. A running slice can
  finish before cancellation takes effect. Cancelling an already-finished
  child is a no-op.
- If the child terminates as cancelled, `Fiber.join fiber` returns
  `Result.Err (Fiber.Child Fiber.Cancelled)`. Otherwise it reports the
  child’s actual outcome.

For fail-fast scripts, `Fiber.join_or_fail` unwraps `Fiber.join` and panics with
the rendered fiber error.

## HTTP responses

Every `Client` request returns a Result. On success the triple contains the
status, `Client.Headers` (a list of name/Bytes pairs) and the requested body.
Redirects are not followed. A 404 or 500 is a response; its body can still fail
strict text or structured decoding. JSON and MessagePack produce `Client.Json`,
the same type as `BuiltinJson.Json`, without requiring the Std.Json converters.

Use `Client.header_bytes name headers` for all matching values in wire order,
or `Client.header_text name headers` for a Result containing their UTF-8 text.
Names compare without ASCII case. A missing name gives an empty list; an empty
value is one entry. Only matching values are decoded. `HeaderInvalidUtf8`
identifies the first invalid matching value and byte, both indexed from zero.

Malformed requests and request headers, known transport failures, invalid body
UTF-8, JSON syntax and malformed MessagePack are distinct `Client.Error` cases.
Opening a 128th nested JSON or MessagePack container stops execution.
The host grant is checked before method and header validation. Permission,
deadline, depth and resource refusals stop the script.

## Process execution

After the Exec capability check, an empty command or NUL in any argument
(including the command) returns `Exec.InvalidArguments`. Resolution, executable
identity and rule checks still stop the script on refusal. A completed child
returns `Ok (Exec.Exited code, stdout, stderr)`, even for a nonzero exit, or
`Exec.Signalled signal` with an optional signal number. Proven operational
errors are `Spawn` or `Io`. `InvalidUtf8 {stream, offset}` identifies the
captured stream and zero-based byte offset. Both streams count toward the
I/O budget even when decoding fails. Limits, deadlines and cancellation are
terminal; execution is never retried.

## Filesystem outcomes

The Filesystem effects resume with Results; `Filesystem.run` preserves the
body's value. A required missing file gives `Err (Filesystem.Io Filesystem.NotFound)`.
Predicates follow links and return `Ok false` only for proven negatives, including
dangling links. They stop at the first positive; otherwise the first operational
failure wins. A sandbox refusal or ambiguous permission failure stops the script.
Invalid glob syntax returns `InvalidPattern`; unrepresentable selected names
return `InvalidPathEncoding`, never a partial list. A failed write or remove may
have already changed the filesystem; there is no rollback or automatic retry.
