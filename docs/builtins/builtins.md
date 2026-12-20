# Hiko Builtins Reference

Builtins are module functions since the #186 cutover: ordinary source
imports `Std.*`, `Hash.Blake3` or `Http.Client` instead of internal
`__Builtin` modules. A
bare alias fails naming its replacement. Policy keys use the module-noun
names from [builtin-audit.md](builtin-audit.md).

Width-specific numeric APIs live in stdlib modules such as `Int32`, `Word32`,
and `Float32`; see [numerics.md](../language/numerics.md). Their raw runtime builtins are
internal aliases, not the public surface.

## Type Signature Contract

Builtin type signatures in `crates/hiko-builtin-meta/src/signatures.rs` are a
soundness-critical contract. The type checker trusts these strings as the source
of truth for builtin return types, so each signature must match the exact runtime
shape produced by the Rust implementation: scalar kind, tuple arity, list element
shape, option/data constructor layout, and opaque host-handle type.

When adding or changing a builtin, update the signature and add or update the
runtime shape sample in `crates/hiko-vm/src/shape_check.rs`. If a builtin cannot
be sampled in a unit test because it is runtime-only, non-returning, or requires
external I/O, it must have an explicit exemption there with a reason.

## Notation

Types use Hiko syntax. A builtin that takes several arguments takes one tuple,
written `a * b`: `substring : String * Natural * Natural -> Result.Result(String, String.Error)` is called as
`substring (s, start, len)`. The authoritative list is
`crates/hiko-builtin-meta/src/signatures.rs`; this page covers the common
builtins and is not exhaustive.

`read_file` returns a typed `InvalidUtf8` error for a file that is not UTF-8
(see [typed outcomes](#typed-outcomes)). For stream, process and HTTP text, see
[Text from outside the program](../language/error-handling.md#text-from-outside-the-program).

## I/O

| Builtin      | Type             | Description                         |
| ------------ | ---------------- | ----------------------------------- |
| `print` | `String -> Result.Result(Unit, Stdio.Error)` | Print string to stdout (no newline) |
| `println` | `String -> Result.Result(Unit, Stdio.Error)` | Print string to stdout with newline |
| `eprint` | `String -> Result.Result(Unit, Stdio.Error)` | Print string to stderr (no newline) |
| `eprintln` | `String -> Result.Result(Unit, Stdio.Error)` | Print string to stderr with newline |
| `read_line` | `Unit -> Result.Result(Option.Option(String), Stdio.Error)` | Read a line from stdin |
| `read_stdin` | `Unit -> Result.Result(String, Stdio.Error)` | Read all remaining stdin |

## Integer domains

`__Builtin.IntegerDomain` is always available and needs no capability. Its
private bridges `natural_of_int`, `positive_of_int`, `natural_to_int` and
`positive_to_natural` stop on an invalid argument. Use the [Std conversions](../language/numerics.md#integer-subranges)
for recoverable errors. Core native results declared as either domain must be
in-range integers, including for host overrides. Nested domain results and
async domain producers are unsupported.

When changing an integer domain, check the [public contract](../language/numerics.md#standard-library-domain-policy),
internal wrapper and native signature together. A range annotation is a
promise about every producer, including overrides. Validate the returned
value before exposing it to Hiko; checking only the outer Result tag cannot
establish a property of a nested payload.

## Type Conversion

The Cargo features below govern compilation, not permission. These requirements
apply to cold and cached imports alike. The [embedded bridges](../../crates/hiko-builtin-meta/src/internal.rs)
provide the native members used by the [Std facades](../../libraries/Std-v0.1.0/modules/).

| Std module | Required for import | Calls available in that build |
| --- | --- | --- |
| Int | `builtin-convert` | `compare` (pure), `of_string`, `to_string`; add `builtin-math` for `abs` |
| Float | `builtin-convert` | `of_int`, `to_string`; add `builtin-math` for `abs`, `ceil`, `floor` and `sqrt` |
| Char | `builtin-convert` | `of_int` and `to_int` |
| Word | `builtin-convert` | `of_int`, `to_int`, `of_string` and `to_string` |
| String | `builtin-string` | All string operations below |
| Format | `builtin-convert` and `builtin-string` | All operations; imports Int and Float for rendering and String for length, substring and join. Natural's integer bridge is always built. |

Math alone does not provide either numeric bridge. Without math, selecting an
unavailable member or referring to it as a value is a compile-time feature
error. Non-strict imports need no grant: calls require the native leaves they
invoke (e.g. `Format.row` needs only `capabilities.string.join`). Strict checks
cover all imported bodies present in the build. See the [policy inventory](builtin-audit.md).

| Builtin           | Type              | Description                                                             |
| ----------------- | ----------------- | ----------------------------------------------------------------------- |
| `int_to_string`   | `Int -> String`   | Integer to decimal string                                               |
| `float_to_string` | `Float -> String` | float to string                                                         |
| `string_to_int` | `String -> Result.Result(Int, Int.Error)` | Parse decimal string to integer |
| `char_to_int`     | `Char -> Int`     | Character to Unicode codepoint                                          |
| `int_to_char` | `Int -> Result.Result(Char, Char.Error)` | Unicode codepoint to character; errors on invalid or out-of-range input |
| `int_to_float`    | `Int -> Float`    | Integer to float                                                        |
| `word_to_int` | `Word -> Result.Result(Int, Word.Error)` | Word to integer; errors if value is above `i64::MAX` |
| `int_to_word` | `Int -> Result.Result(Word, Word.Error)` | Integer to word; errors if value is negative |
| `word_to_string`  | `Word -> String`  | Word to decimal string                                                  |
| `string_to_word` | `String -> Result.Result(Word, Word.Error)` | Parse decimal string to word; errors on invalid input or overflow |

## String Operations

| Builtin              | Type                                 | Description                            |
| -------------------- | ------------------------------------ | -------------------------------------- |
| `string_length`      | `String -> Natural`                  | Number of Unicode scalar values        |
| `string_byte_length` | `String -> Natural`                  | Number of UTF-8 bytes                  |
| `substring` | `String * Natural * Natural -> Result.Result(String, String.Error)` | Substring from start index with length |
| `string_contains`    | `String * String -> Bool`            | Does haystack contain needle           |
| `trim`               | `String -> String`                   | Strip leading/trailing whitespace      |
| `split`              | `String * String -> List(String)`     | Split string by delimiter              |
| `string_replace`     | `String * String * String -> String` | Replace all occurrences                |
| `string_join`        | `List(String) * String -> String`     | Join list with separator               |
| `starts_with`        | `String * String -> Bool`            | Prefix test                            |
| `ends_with`          | `String * String -> Bool`            | Suffix test                            |
| `to_upper`           | `String -> String`                   | Uppercase                              |
| `to_lower`           | `String -> String`                   | Lowercase                              |

## Math

| Builtin     | Type             | Description              |
| ----------- | ---------------- | ------------------------ |
| `sqrt`      | `Float -> Float` | Square root              |
| `abs_int` | `Int -> Result.Result(Int, Int.Error)` | Absolute value (integer) |
| `abs_float` | `Float -> Float` | Absolute value (float)   |
| `floor` | `Float -> Result.Result(Int, Float.Error)` | Floor to integer |
| `ceil` | `Float -> Result.Result(Int, Float.Error)` | Ceiling to integer |

## File System

| Builtin           | Type                      | Description                               |
| ----------------- | ------------------------- | ----------------------------------------- |
| `read_file`       | `String -> Result.Result(String, Filesystem.Error)` | Read entire UTF-8 file; see [typed outcomes](#typed-outcomes) |
| `read_file_bytes` | `String -> Result.Result(Bytes, Filesystem.Error)` | Read entire file as raw bytes |
| `write_file` | `String * String -> Result.Result(Unit, Filesystem.Error)` | Write string to file (creates/overwrites) |
| `file_exists` | `String -> Result.Result(Bool, Filesystem.Error)` | Does path exist |
| `remove_file` | `String -> Result.Result(Unit, Filesystem.Error)` | Delete a file |
| `create_dir` | `String -> Result.Result(Unit, Filesystem.Error)` | Create directory (recursive) |
| `is_dir` | `String -> Result.Result(Bool, Filesystem.Error)` | Is path a directory |
| `is_file` | `String -> Result.Result(Bool, Filesystem.Error)` | Is path a regular file |
| `list_dir` | `String -> Result.Result(List(String), Filesystem.Error)` | List directory entries |
| `glob` | `String -> Result.Result(List(String), Filesystem.Error)` | Glob pattern matching |
| `walk_dir` | `String -> Result.Result(List(String), Filesystem.Error)` | Recursive directory walk |

## Path

| Builtin     | Type                        | Description                                              |
| ----------- | --------------------------- | -------------------------------------------------------- |
| `path_join` | `String * String -> String` | Join two path components without touching the filesystem |

## HTTP

| Builtin        | Type                                                                                         | Description                                                        |
| -------------- | -------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| `http_get` | `String -> Result.Result(Int * Client.Headers * String, Client.Error)` | GET url, returns (status, headers, body) |
| `http` | `String * String * List(String * String) * String -> Result.Result(Int * Client.Headers * String, Client.Error)` | Full HTTP: (method, url, headers, body) -> (status, headers, body) |
| `http_json` | `String * String * List(String * String) * String -> Result.Result(Int * Client.Headers * Client.Json, Client.Error)` | HTTP with JSON-parsed body |
| `http_msgpack` | `String * String * List(String * String) * String -> Result.Result(Int * Client.Headers * Client.Json, Client.Error)` | HTTP with msgpack-parsed body |
| `http_bytes` | `String * String * List(String * String) * String -> Result.Result(Int * Client.Headers * Bytes, Client.Error)` | HTTP with raw bytes body |
| `http_header_bytes` | `String * Client.Headers -> List(Bytes)` | Matching values in order |
| `http_header_text` | `String * Client.Headers -> Result.Result(List(String), Client.Error)` | Strict UTF-8 for matching values only |

`Client.Headers` is `List(String * Bytes)`. Statuses including 3xx, 4xx and
5xx are responses. Redirects are not followed. Header helpers need no HTTP grant.

Decoded response bodies have the canonical JSON type `BuiltinJson.Json`, which
`Std.Json` names `Json.Json`. In HTTP-only builds you can carry the body as
`BuiltinJson.Json` but cannot inspect its constructors. To inspect it, enable
`builtin-json` and import `Std.Json`.

`Http.Client.request_msgpack` decodes the JSON-compatible subset of MessagePack,
not arbitrary MessagePack values. Use string keys for maps. Duplicate keys keep
the last value, and NaN becomes `Json.JNull`. Use `request_bytes` for the raw body.

`Http.Client.request_json` and `Http.Client.request_msgpack` follow the
[JSON nesting limit](#json), counting maps as objects. Exceeding it stops the
script with `JSON nesting limit exceeded` or `http_msgpack: depth limit exceeded`,
respectively. A malformed body detected first returns a recoverable error instead.

In the threaded runtime, `http_get` and `read_file` suspend the process instead of blocking the worker thread.

### Typed outcomes

A builtin that returns `Result.Result` has two channels (#280):

- `Result.Err` carries a failure the caller can handle. For `read_file`:
  `Filesystem.Io Filesystem.NotFound`, proven operational failures such as
  `Filesystem.Io Filesystem.PermissionDenied`, and `Filesystem.InvalidUtf8`
  with the byte offset of the first invalid sequence.
- Sandbox denials, unknown causes, resource limits and cancellation stop the script.

With several allowed folders, only a proven miss advances a required file
lookup. See [filesystem outcomes](../language/error-handling.md#filesystem-outcomes)
for predicate precedence and the limits of partial writes.

The bytes read are charged before the outcome is used, so an exhausted
budget stops the script even when the text turns out to be invalid. Both
runtimes build the same outcome.

Each native error layout is declared once in Rust (`native_error!` in
`hiko-builtin-meta`). The owning module declares the matching
`datatype`, and the compiler checks it against the Rust layout: names, order
and payloads, as it does for `Option.Option`. A datatype with the same
spelling anywhere else is a different type.

## JSON

Use `import Std.Json` for the typed JSON ADT (`JNull | JBool | JInt | JFloat | JStr | JArray | JObject`).

| Builtin          | Type                        | Description                           |
| ---------------- | --------------------------- | ------------------------------------- |
| `Json.parse` | `String -> Result.Result(Json.Json, Json.Error)` | Parse text into a JSON value |
| `Json.to_string` | `Json.Json -> Result.Result(String, Json.Error)` | Serialize a JSON value |
| `json_get` | `Json.Json * List(Json.PathPart) -> Result.Result(Option.Option(Json.Json), Json.Error)` | Follow a typed path; None for a missing key or index |
| `json_keys` | `Json.Json -> Result.Result(List(String), Json.Error)` | Object keys |
| `json_length` | `Json.Json -> Result.Result(Natural, Json.Error)` | Array or object size, or UTF-8 byte length |

The JSON datatype is owned by the embedded `BuiltinJson` module. `Std.Json`
re-exports its type and constructors, so values built with `Json.JInt`,
`Json.JArray` and the other constructors can be matched and serialized directly.
Parsing as an unrelated Hiko type or serializing a function is a type error.

`Json.parse` accepts up to 127 nested arrays and objects, counting the outer
container as one. Entering a 128th stops the script with `JSON nesting limit exceeded`,
even if the caller ignores the result. A syntax error detected first returns
`Result.Err (Json.InvalidSyntax {line, column})`.

The host converters `json_parse` and `json_to_string` are available only while
the embedded `__Builtin.Json` module is compiled. Direct calls report the
replacement and `import Std.Json`; source cannot redefine `BuiltinJson.Json`.
The existing `capabilities.json.json_parse` and
`capabilities.json.json_to_string` policy keys still control these operations.

## Forward-only JSON reader

`import Std.JsonReader` exposes an opaque, shared mutable cursor, not a DOM or
random-access view. Build with the independent `builtin-json-reader` feature
(default-off; `builtin-json` does not imply it), then separately grant
`json_reader = true` in `[capabilities]`. No older JSON grant enables it.
The `__Builtin.JsonReader` primitives are module-private.

Except for `of_string` and `close`, operations return `Result.Result(value, JsonReader.Error)`.
Import `Std.Result` and match the outcome before using its payload.
Create with `of_string`, classify with `kind`, enter objects/arrays with
`begin_object`/`begin_array`, and advance with `next_field`/`next_item`.
`find_next_field name reader` searches remaining literal fields in source order,
including duplicates. `next_field` succeeds with `Option.Option(String)`; import
`Std.Option` to match `Option.Some`/`Option.None`. Consume pending values before
advancing: use `read_null`, `read_bool`, `read_string`, `read_number_text`,
`read_int`, `read_word`, `read_float`, or `skip`. Int/word require checked integer
tokens; raw number text retains spelling; floats reject nonfinite/underflow results.
`read_json_text` consumes/validates one pending value and copies its exact JSON
source, excluding outer whitespace. Unlike `read_string`, it keeps quotes/escapes,
interior whitespace, duplicates and raw numbers. It does not validate the unread
suffix. The independent result survives reader close/GC, can be sent to a child,
and can be passed to `of_string` for an independent cursor. No general writer or
DOM is added; output admission uses actual copy size before allocation.

Matching `finish_object`/`finish_array` drains and pops a container, including after
an end marker. `finish` drains all frames/root and validates EOF, then closes;
repeating it returns `Result.Err JsonReader.Closed`. `close` is idempotent discard without validation. Failures on
a valid owner release it, invalidating all aliases; earlier results remain valid.
Handles have identity equality and cannot cross process boundaries, even nested.
Input is limited to 1 MiB and depth128. Native payload/output admission, slot
release and tariff details are in the [reader contract](../rnd/json-reader.md#hiko-surface-and-lifetime)
and [execution bounds](../architecture/execution-bounds.md). No calibrated reader
speed or complete physical-memory bound is established.

## Bytes

| Builtin           | Type                         | Description                    |
| ----------------- | ---------------------------- | ------------------------------ |
| `bytes_length`    | `Bytes -> Natural`           | Number of bytes                |
| `bytes_to_string` | `Bytes -> Result.Result(String, Bytes.Error)` | Decode UTF-8 |
| `string_to_bytes` | `String -> Bytes`            | Encode UTF-8                   |
| `bytes_get` | `Bytes * Natural -> Option.Option(Int)` | Byte at index (0–255), or None |
| `bytes_slice` | `Bytes * Natural * Natural -> Result.Result(Bytes, Bytes.Error)` | Slice from start with length |
| `random_bytes` | `Natural -> Result.Result(Bytes, RandomError.Error)` | Cryptographically random bytes |

## Hash

| Builtin  | Type              | Description                            |
| -------- | ----------------- | -------------------------------------- |
| `blake3` | `Bytes -> String` | BLAKE3 digest as 64-char lowercase hex |

## Random Number Generation

Pure functional RNG (PCG-XSH-RR). State is threaded explicitly — no mutation.

| Builtin     | Type                       | Description                                |
| ----------- | -------------------------- | ------------------------------------------ |
| `rng_seed`  | `Bytes -> Rng`             | Create RNG from seed bytes                 |
| `rng_bytes` | `Rng * Natural -> Bytes * Rng` | Generate N random bytes, return new state |
| `rng_int` | `Rng * Positive -> Natural * Rng` | Random int in [0, bound), return new state |

## Regex

| Builtin         | Type                                 | Description                                    |
| --------------- | ------------------------------------ | ---------------------------------------------- |
| `regex_match` | `String * String -> Result.Result(Bool, Regex.Error)` | Does string match pattern |
| `regex_replace` | `String * String * String -> Result.Result(String, Regex.Error)` | Replace matches: (input, pattern, replacement) |

## Time

| Builtin        | Type          | Description                                                                                                                                      |
| -------------- | ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| `epoch`        | `Unit -> Int` | Unix timestamp in seconds (wall clock)                                                                                                           |
| `epoch_ms` | `Unit -> Result.Result(Int, Time.Error)` | Unix timestamp in milliseconds (wall clock) |
| `monotonic_ms` | `Unit -> Int` | Monotonic clock in milliseconds since first call. Uses `Instant::now()` — never goes backward, not affected by NTP. Use for measuring durations. |
| `sleep` | `Natural -> Result.Result(Unit, Time.Error)` | Pause for N milliseconds. In threaded runtime, suspends the process instead of blocking. |

## Environment & System

| Builtin  | Type                                            | Description                                                 |
| -------- | ----------------------------------------------- | ----------------------------------------------------------- |
| `getenv` | `String -> Result.Result(Option.Option(String), Env.Error)` | None when absent; Some "" when present but empty |
| `exec` | `String * List(String) -> Result.Result(Exec.Status * String * String, Exec.Error)` | Completed status, stdout and stderr |
| `exit`   | `Int -> Unit`                                   | Exit process with status code                               |
| `panic`  | `String -> a`                                  | Abort with error message                                    |

### Exec policy

`exec` runs a program directly, with no shell, and only as the run config
allows. There are two kinds of permission, and a call needs one of them:

```toml
[capabilities.exec.run]
enabled = true
# These commands may run with any arguments.
allowed_commands = ["git"]

# This command may run only with exactly these arguments.
[[capabilities.exec.run.allow]]
argv = ["mise", "run", "//cell:sre-check"]

# With rest = "any", these arguments are a fixed prefix: more may follow.
[[capabilities.exec.run.allow]]
argv = ["mise", "run", "//cell:logs", "--"]
rest = "any"   # default "none"
```

- **The command matches by file, not by name.** When the VM is built, each
  configured command (an `allowed_commands` entry, or `argv[0]` of a rule) is
  resolved to a file: a path is used as written, and a bare name is looked
  up in `PATH`. A call's program is resolved the same way when it runs, and
  must be the same file (device and inode on Unix). So `./mise` or
  `/opt/other/mise` is refused unless it is the configured file, and a
  symlink is followed to its target.
- **A replaced file is refused.** The VM holds each allowed executable
  open while it runs, so the file's inode cannot be freed and reused. A
  file created at the same path, by deleting and recreating it or by
  renaming over it, always has a different inode, and `exec` refuses it.
  This does not depend on timestamps (#160). An execute-only executable
  (no read permission bits at all), which the VM cannot open, is not held
  open; it is checked by device, inode, change time and size only. Any other
  error opening it (no file descriptors left, or a permission denied by an
  ACL or a security module) leaves the command out of the policy, and a
  refusal lists the error.
- **A refusal does not show the arguments**, only how many there were:
  arguments can hold secrets, and refusals end up in logs.
- **Arguments match as strings, exactly.** There is no globbing, trimming or
  splitting: `"run check"` is one argument and does not match `"run",
  "check"`; an empty string is an argument. With `rest = "any"`, only
  arguments after the prefix are free.
- A NUL in the program or an argument is refused. A rule with an empty
  `argv`, or an empty command, is a config error.
- Child processes have the same permissions as their parent.
- The program's `argv[0]` is the command the script ran (`git`, or
  `/bin/ls`), as a shell would pass it, not the resolved file or
  `/proc/self/fd/N`: busybox-style tools dispatch on it.

What the allowlist does **not** guarantee:

- **Writes to the allowed file itself.** The check compares the file's
  change time and size, so a write that keeps the size and lands within one
  timestamp tick of the policy can go unnoticed. The other way round, any
  change to the file's change time (a write, `chmod`, `touch`, a new hard
  link, an extended attribute) makes `exec` refuse it until the VM is
  started again, with an error that says the file changed. Keep allowed executables
  in directories, and as files, that the script's user cannot write.
- **A replacement between the check and the spawn, except for ELF binaries
  on Linux.** On Linux the VM runs an allowed ELF binary through the file it
  holds open (`/proc/self/fd/N`), so a file swapped in at the path does not
  run. Everything else runs by path: the VM checks the path just before it
  spawns and the OS then opens it again, so a file swapped in during that
  short window runs. On Linux that is a `#!` script or a binfmt_misc binary
  (their interpreter opens the path itself), an execute-only file (not held
  open), or a system without `/proc`. `hiko run` prints an `info:` line for
  each such command when it starts, so the weaker protection is never
  silent. macOS and other systems always run by path: macOS cannot run a
  program through an open descriptor (`execve` of `/dev/fd/N` fails with
  `EACCES`). The defence is the same: the script's user must not be able to
  write to the allowed executable or its directory.
- **A write in place after the check.** The descriptor names the same inode
  as the path, so on Linux too, a write to the allowed file itself between
  the check and the spawn runs the new content.
- **What the program does.** Arguments are fixed, but the program itself
  may read files, environment variables or configuration that the script can
  change.
- `build-vm` writes the rules into the generated binary.

## Concurrency (threaded runtime)

| Builtin         | Type                     | Description                              |
| --------------- | ------------------------ | ---------------------------------------- |
| `spawn`         | `(Unit -> a) -> Pid(a)` | Spawn an isolated process                |
| `await_process` | `Pid(a) -> a`           | Block until a child process completes    |
| `cancel`        | `Pid(a) -> Unit`         | Cooperatively cancel a child process     |
| `wait_any`      | `List(Pid(a)) -> Pid(a)`  | Wait until any child in the set finishes |

A pid records what its child returns: `spawn (fn () => 42)` is a `Pid(Int)`,
and awaiting it gives an `Int`. Annotate a pid with its result type (`Pid(Int)`),
or use `Pid(a)` in a polymorphic wrapper. Pids with the same result type compare
with `=`; a heterogeneous `wait_any` list reports the conflicting pid types.

`BuiltinFiber.AwaitResult` and `BuiltinFiber.Error` are runtime-owned
nominal types, reserved even before `__Builtin.Fiber` is imported. Source
cannot redefine them with a datatype, type alias or signature ascription.
Only the embedded internal module defines their constructors; its constructor
order matches the runtime tags. Import it to match a typed await result.

`wait_any [p1, p2, ..., pn]` is deterministic: it blocks until at least one listed child has completed, then returns the leftmost PID in the original input list whose child is complete. If multiple children complete concurrently, input list order breaks ties. A child completion is only a wakeup signal; it is not automatically the winner.

The raw builtins are intended to sit under `Std.Fiber`, which provides the user-facing structured-concurrency surface (`Fiber.spawn`, `Fiber.join`, `Fiber.both`, `Fiber.all`, `Fiber.first`, `Fiber.any`). `Fiber.join` is `Result`-typed, so child/runtime failure is handled as a value rather than propagating failure to the parent. `Fiber.both` and `Fiber.all` return the first failure as soon as it happens, and cancel the other fibers.

`Fiber.all`, `join_all` and `both` use the runtime-only `fiber_await_all`
primitive (`List(Pid(a)) -> BuiltinFiber.AwaitResult(List(a))`). Its independent,
default-off grant is `[capabilities.fiber.join_all] enabled = true`;
it grants accepted-child await/cancel/reap authority, not spawn or individual
fiber leaves. `all` and `both` additionally need `capabilities.fiber.spawn`.
The `core`, `benchmark` and `software-developer-role` profiles grant these
explicitly. Non-strict `Std.Fiber` imports defer denied leaves until invocation;
strict mode still checks every imported body. The host must compile
`builtin-process`; a policy cannot enable an omitted Cargo feature.

Bulk admission accepts at most 10,000 entries, with input-order invalidity
before ready child failures. A group-local error cancels/reaps only positively
owned named children, never foreign outcomes; parent failure/cancellation still
cleans up all its children. Reaped/duplicate results report `AlreadyJoined`,
rendered "result unavailable/reaped; ownership no longer known". The separate
`limits.max_join_group_bytes` defaults to 64 MiB, shared tree-wide, with logical
weights 512/group + 256/input entry plus retained result/error footprints.
Aggregate list/protected-result size also obeys the parent's `max_message_bytes`,
even for an empty result. These are logical bounds, not RSS or a bound on all
unregistered tombstones. See [owned bulk joins](../architecture/runtime.md#owned-bulk-joins)
for cleanup, ordering, transfer and sequential-runtime limitations.

## Testing

| Builtin     | Type                       | Description                   |
| ----------- | -------------------------- | ----------------------------- |
| `assert`    | `Bool * String -> Unit`    | Assert condition with message |
| `assert_eq` | `a * a * String -> Unit` | Assert equality with message  |
