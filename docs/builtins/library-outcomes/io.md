# io outcome matrix

**Proposal, not implemented.** See [scope and notation](index.md),
[rules](rules.md), [native boundaries](boundaries.md) and [checks](checks.md).
Baseline: `91fe6b13b94f0788b33da4308f72b55d357ae7a1`.

## Std.Bytes

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Bytes.t`](../../../libraries/Std-v0.1.0/modules/Bytes.hml#L4) (type) | `type t = bytes` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | — |
| [`Bytes.length`](../../../libraries/Std-v0.1.0/modules/Bytes.hml#L6) (function) | `bytes -> int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinBytes.length` |
| [`Bytes.to_string`](../../../libraries/Std-v0.1.0/modules/Bytes.hml#L8) (function) | `bytes -> string` | `bytes -> R<string, Bytes.error>` | [utf8](rules.md#utf8) / [B](checks.md#b) | `BuiltinBytes.to_string` |
| [`Bytes.of_string`](../../../libraries/Std-v0.1.0/modules/Bytes.hml#L10) (function) | `string -> bytes` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinBytes.of_string` |
| [`Bytes.get`](../../../libraries/Std-v0.1.0/modules/Bytes.hml#L12) (function) | `int -> bytes -> int` | `int -> bytes -> O<int>` | [byte-lookup](rules.md#byte-lookup) / [B](checks.md#b) | `BuiltinBytes.get` |
| [`Bytes.slice`](../../../libraries/Std-v0.1.0/modules/Bytes.hml#L14) (function) | `int -> int -> bytes -> bytes` | `int -> int -> bytes -> R<bytes, Bytes.error>` | [range](rules.md#range) / [B](checks.md#b) | `BuiltinBytes.slice` |

## Std.String

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`String.length`](../../../libraries/Std-v0.1.0/modules/String.hml#L18) (function) | `string -> int` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.length` |
| [`String.substring`](../../../libraries/Std-v0.1.0/modules/String.hml#L20) (function) | `int -> int -> string -> string` | `int -> int -> string -> R<string, String.error>` | [range](rules.md#range) / [B](checks.md#b) | `BuiltinString.substring` |
| [`String.contains`](../../../libraries/Std-v0.1.0/modules/String.hml#L22) (function) | `string -> string -> bool` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.contains` |
| [`String.starts_with`](../../../libraries/Std-v0.1.0/modules/String.hml#L24) (function) | `string -> string -> bool` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.starts_with` |
| [`String.ends_with`](../../../libraries/Std-v0.1.0/modules/String.hml#L26) (function) | `string -> string -> bool` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.ends_with` |
| [`String.trim`](../../../libraries/Std-v0.1.0/modules/String.hml#L28) (function) | `string -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.trim` |
| [`String.split`](../../../libraries/Std-v0.1.0/modules/String.hml#L30) (function) | `string -> string -> string list` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.split` |
| [`String.replace`](../../../libraries/Std-v0.1.0/modules/String.hml#L32) (function) | `string -> string -> string -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.replace` |
| [`String.join`](../../../libraries/Std-v0.1.0/modules/String.hml#L34) (function) | `string -> string list -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.join` |
| [`String.upper`](../../../libraries/Std-v0.1.0/modules/String.hml#L36) (function) | `string -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.upper` |
| [`String.lower`](../../../libraries/Std-v0.1.0/modules/String.hml#L38) (function) | `string -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinString.lower` |

## Std.Env

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Env.get`](../../../libraries/Std-v0.1.0/modules/Env.hml#L8) (function) | `string -> string` | `string -> R<O<string>, Env.error>` | [env](rules.md#env) / [E](checks.md#e) | `BuiltinEnv.get` |

## Std.Stdio

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Stdio.print`](../../../libraries/Std-v0.1.0/modules/Stdio.hml#L13) (function) | `string -> unit` | `string -> R<unit, Stdio.error>` | [stdio](rules.md#stdio) / [S](checks.md#s) | `BuiltinStdio.print` |
| [`Stdio.println`](../../../libraries/Std-v0.1.0/modules/Stdio.hml#L15) (function) | `string -> unit` | `string -> R<unit, Stdio.error>` | [stdio](rules.md#stdio) / [S](checks.md#s) | `BuiltinStdio.println` |
| [`Stdio.eprint`](../../../libraries/Std-v0.1.0/modules/Stdio.hml#L17) (function) | `string -> unit` | `string -> R<unit, Stdio.error>` | [stdio](rules.md#stdio) / [S](checks.md#s) | `BuiltinStdio.eprint` |
| [`Stdio.eprintln`](../../../libraries/Std-v0.1.0/modules/Stdio.hml#L19) (function) | `string -> unit` | `string -> R<unit, Stdio.error>` | [stdio](rules.md#stdio) / [S](checks.md#s) | `BuiltinStdio.eprintln` |
| [`Stdio.read_line`](../../../libraries/Std-v0.1.0/modules/Stdio.hml#L21) (function) | `unit -> string` | `unit -> R<O<string>, Stdio.error>` | [stdin](rules.md#stdin) / [S](checks.md#s) | `BuiltinStdio.read_line` |
| [`Stdio.read_stdin`](../../../libraries/Std-v0.1.0/modules/Stdio.hml#L23) (function) | `unit -> string` | `unit -> R<string, Stdio.error>` | [stdin](rules.md#stdin) / [S](checks.md#s) | `BuiltinStdio.read_stdin` |

## Std.Filesystem

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Filesystem.ReadText`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L5) (effect) | `effect ReadText of string` | `effect ReadText of string => R<string, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.ReadBytes`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L7) (effect) | `effect ReadBytes of string` | `effect ReadBytes of string => R<bytes, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.WriteText`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L9) (effect) | `effect WriteText of string * string` | `effect WriteText of string * string => R<unit, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.Exists`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L11) (effect) | `effect Exists of string` | `effect Exists of string => R<bool, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.ListEntries`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L13) (effect) | `effect ListEntries of string` | `effect ListEntries of string => R<string list, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.Remove`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L15) (effect) | `effect Remove of string` | `effect Remove of string => R<unit, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.CreateDirectory`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L17) (effect) | `effect CreateDirectory of string` | `effect CreateDirectory of string => R<unit, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.IsDirectory`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L19) (effect) | `effect IsDirectory of string` | `effect IsDirectory of string => R<bool, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.IsRegularFile`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L21) (effect) | `effect IsRegularFile of string` | `effect IsRegularFile of string => R<bool, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.GlobMatches`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L23) (effect) | `effect GlobMatches of string` | `effect GlobMatches of string => R<string list, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.Walk`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L25) (effect) | `effect Walk of string` | `effect Walk of string => R<string list, Filesystem.error>` | [fs-effect](rules.md#fs-effect) / [F](checks.md#f) | — |
| [`Filesystem.read_text`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L27) (function) | `string -> string` | `string -> R<string, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.read_bytes`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L29) (function) | `string -> bytes` | `string -> R<bytes, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.write_text`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L31) (function) | `string -> string -> unit` | `string -> string -> R<unit, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.exists`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L33) (function) | `string -> bool` | `string -> R<bool, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.list_entries`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L35) (function) | `string -> string list` | `string -> R<string list, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.remove`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L37) (function) | `string -> unit` | `string -> R<unit, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.create_directory`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L39) (function) | `string -> unit` | `string -> R<unit, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.is_directory`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L41) (function) | `string -> bool` | `string -> R<bool, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.is_regular_file`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L43) (function) | `string -> bool` | `string -> R<bool, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.glob_matches`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L45) (function) | `string -> string list` | `string -> R<string list, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.walk`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L47) (function) | `string -> string list` | `string -> R<string list, Filesystem.error>` | [filesystem](rules.md#filesystem) / [F](checks.md#f) | — |
| [`Filesystem.join`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L49) (function) | `string * string -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinPath.join` |
| [`Filesystem.run`](../../../libraries/Std-v0.1.0/modules/Filesystem.hml#L51) (function) | `(unit -> 'a) -> 'a` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinFilesystem.create_directory`, `BuiltinFilesystem.exists`, `BuiltinFilesystem.glob`, `BuiltinFilesystem.is_directory`, `BuiltinFilesystem.is_regular_file`, `BuiltinFilesystem.list_entries`, `BuiltinFilesystem.read_bytes`, `BuiltinFilesystem.read_text`, `BuiltinFilesystem.remove`, `BuiltinFilesystem.walk`, `BuiltinFilesystem.write_text` |

## Std.Path

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Path.join`](../../../libraries/Std-v0.1.0/modules/Path.hml#L6) (function) | `string * string -> string` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinPathJoin.join` |

## Std.Exec

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Exec.run`](../../../libraries/Std-v0.1.0/modules/Exec.hml#L11) (function) | `string -> string list -> int * string * string` | `string -> string list -> R<Exec.status * string * string, Exec.error>` | [exec](rules.md#exec) / [X](checks.md#x) | `BuiltinExec.exec` |

## Std.System

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`System.exit`](../../../libraries/Std-v0.1.0/modules/System.hml#L10) (function) | `int -> unit` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinSystemExit.exit` |
| [`System.panic`](../../../libraries/Std-v0.1.0/modules/System.hml#L12) (function) | `string -> 'a` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinSystemPanic.panic` |

## Std.Testing

| Export | Baseline signature/declaration | Proposed signature/disposition | Rule / case family | Direct native references (baseline) |
|---|---|---|---|---|
| [`Testing.check`](../../../libraries/Std-v0.1.0/modules/Testing.hml#L10) (function) | `bool -> string -> unit` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinTesting.assert` |
| [`Testing.equal`](../../../libraries/Std-v0.1.0/modules/Testing.hml#L12) (function) | `'a -> 'a -> string -> unit` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinTesting.assert_eq` |
| [`Testing.fail`](../../../libraries/Std-v0.1.0/modules/Testing.hml#L14) (function) | `string -> 'a` | `same` | [keep](rules.md#keep) / [T](checks.md#t) | `BuiltinTesting.panic` |
