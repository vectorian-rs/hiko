# Code Mode: which strings should an agent have to write?

Research at `a9051e4`. The [search task](../../benchmarks/code_mode_strings.hml) runs
on current Hiko. Raw literals, a search service and persistent sessions are proposals.
No model results; effects on success rate and cost are **unmeasured**.

**Keep interpolation for display. Pass data to tools as data.** Suppose the user
wants to find the literal text `a.*` under a directory named `-{x} "$1"`. A shell
command makes the agent account for quoting, option parsing and regex syntax. A
request with a separate root and `Literal "a.*"` needs none of those conventions
from the caller. The same bytes `a.*` mean different things in literal and regex
mode. Test the mode as well as the bytes.

## What Hiko already does

```sml
val name = "Peter"
val plain = "Hello {name}"
val greeting = $"Hello {name}"
val label = $"{{{name}}}"
val pattern = "\\b(handle|perform|resume)\\b"
```

`plain` keeps `{name}`, `greeting` ends in `Peter`, and `label` is `{Peter}`.
[Templates](../language/definition.md#string-templates) take a single lowercase-initial
`String` name per hole. Bind a field or convert a count first. No expressions,
implicit conversion or second pass over inserted text. `{{` and `}}` emit braces;
`\x7B` emits text, not a hole opener. The [parser](../../crates/hiko-syntax/src/parser/expr.rs)
lowers templates to literals, annotated references or concatenation, not an encoder
for the next language.

The [lexer](../../crates/hiko-syntax/src/lexer.rs) accepts `\n`, `\r`, `\t`, `\0`,
`\\`, `\"` and `\xHH` in both forms. `\b`, `\d` and `\u{1F600}` are not Hiko
escapes. Two different mistakes need different remedies:

| Hiko source | What happens | What would help |
|---|---|---|
| `"\d+"` | `unknown escape sequence: \d` at the two offending characters | Suggest `"\\d+"` for a literal backslash. Don't suggest unsupported syntax. |
| `"fixtures/tag\new"` | Valid `String` containing a newline | Compare with the intended `"fixtures/tag\\new"`. No unknown-escape diagnostic can catch this. |

## Before reserving a prefix

These are **calls today**, not new literals. Check them with the current compiler:

```sml
fun f s = s
fun r a b = (a, b)
val text = f"{name}"
val chars = r#"x"#"y"
```

`text` is the literal `{name}`. `chars` pairs two characters: `#"x"` and `#"y"`.
Even the first part of the second call looks like a complete Rust raw string.
Likewise `r"x"`, `regex"x"`, `path"x"` and `url"x"` can apply ordinary functions.
A lexer cannot decide by looking up which functions are in scope. Don't repurpose
these spellings silently or add `f` as a synonym for `$`.

If literal transcription still fails after the guide below, compare ordinary strings
with a **prototype**, not a second template language. Try requiring at least two
hashes, e.g. `r##"\bword\b"##` or `r###"contains "## here"###`. This avoids the
two calls above; it is not a compatibility proof. Close at the first quote followed
by the opener’s number of hashes. Preserve newlines, quotes, braces and backslashes
literally; no dedent, escapes, interpolation or recursive parsing. A longer delimiter
admits a shorter closing sequence as text. Bound the delimiter length and report an
unterminated literal at its opener. Reject the design if existing programs change
meaning. Check adjacent applications and characters, exact and near closers, empty
and multiline bodies, UTF-8 spans and formatter round trips with both parsers
([syntax checks](../project/dev-standard.md#parser-and-formatter-standards)).

## Which layer owns each interpretation?

| Need | Prefer | What remains to check |
|---|---|---|
| A human-readable label | `$"search {{{root}}}"` or `"search {" ^ root ^ "}"` | Same text. Neither quotes a shell argument or redacts secrets. |
| A JSON payload | Construct `Json.JObject` with `Json.JStr` values and handle [Json.to_string](../../libraries/Std-v0.1.0/modules/Json.hml)'s result. | Test round trips with quotes, control characters and braces. Raw text only helps for fixed fixtures. |
| A search | Distinguish literal and regex requests. Keep root, glob and options separate. | A tag selects a grammar; it doesn't validate the pattern. [Std.Regex](../../libraries/Std-v0.1.0/modules/Regex.hml) takes strings and can return `InvalidPattern` at runtime. |
| A path or URL | Try separate types with checked constructors before special literal syntax. | Shape is not permission. Recheck the resolved target against current host policy. |

[Build features and grants](../builtins/builtin-domains.md#two-tier-gate-model) are
separate. JSON and regex are optional; the fixture needs neither. Before considering
compile-time regex literals, require agreement with the selected engine and limits,
a source span for bad constants such as `(abc`, and a fallible path for dynamic
patterns. Don't make every build depend on an optional engine to parse strings.
If a host uses [direct exec](../builtins/builtins.md#exec-policy), keep argv separate;
the program still parses options. A narrow search adapter should own that translation,
including handling leading dashes. Never interpolate a command for a shell.

## A paired task for agents

This complements the [Code Mode queue experiment](https://github.com/vectorian-rs/hiko/pull/378)
without requiring its branch. The observable result here is the request **before**
execution, not search hits. Equivalent regex spellings don't count: the task asks
for exact forwarding. No filesystem, shell, network or regex engine is involved in
scoring.

Target **macOS and Linux**. In the fallback `fixtures/tag\new`, `/` separates
components and the backslash is part of the directory name. Do not normalize it.
The [VM test](../../crates/hiko-vm/tests/stdlib.rs) uses bundled modules and checks
all six output lines in the [test matrix](../../.github/workflows/test.yml):

```sh
cargo test --locked -p hiko-vm --test stdlib code_mode_strings
```

After the [local library install](../../README.md#quick-start), run the trusted
reference from the repository root:

```sh
cargo run --locked -q -p hiko-cli -- run --strict --policy core benchmarks/code_mode_strings.hml
```

Expect `ok` for both members of each pair. A mismatch prints the wrong fields;
exit zero alone is not a pass.

| Pair | Change one input | Mistake caught |
|---|---|---|
| `root/given`, `root/default` | `src` → empty | Wrong fallback bytes, including valid escapes |
| `mode/regex`, `mode/literal` | `Words` → `Exact` with the very same pattern text | Treating all text as regex |
| `data/plain`, `data/special` | `docs` → a root with leading dash, braces, quotes, `$1` and a literal `\n` | Quoting, expanding or decoding runtime data again |

**Prompt A** (give only this block):

```text
Return only one pure Hiko function request folder query. No imports or I/O.
Provided before your function:
datatype Query = Words | Exact of String
datatype Pattern = Literal of String | Regular of String
type Request = {root : String, pattern : Pattern, label : String}
Provided after it: val submit : String -> Query -> Request = request

The examples below are desired text, not Hiko source. Preserve every backslash.
Use folder unchanged unless empty, then use fixtures/tag\new as root.
For Words send Regular with exactly \b(handle|perform|resume)\b as its text.
For Exact send Literal with the supplied text unchanged.
The label is search followed by a space and the root inside literal braces.
For root src it is search {src}. Do not run a search.
```

**B** appends only this guide:

```text
Ordinary strings keep braces. Write a backslash as \\ and a quote as \".
Use ^ to concatenate, or $"Hello {name}" with a local String name.
In a template write {{ and }} for literal braces. Inserted values stay data.
```

Use fresh contexts in randomized A/B order with the same model, sampling settings,
transport and budget. Keep the decoded submission fixed across all six cases.
Record transport failures separately from parse/type errors, runtime failures and
wrong fields. Score first-attempt all-six success per submission, not six independent
samples. Report paired wins/losses and repair turns separately. A guide win alone
doesn't establish a need for raw strings. Test a raw prototype against B with the
same request type; vary the tool interface or session model in separate trials.

For hand-checked controls replace only the marked submission in a copy. Try the
single-backslash fallback above: only `root/default` should report `root label`.
Changing `Literal text` to `Regular text` should fail the three `Exact` cases only.
This in-process grader is **not** for untrusted code. [Core](../../policies/core.policy.toml)
grants more than printing. Before model trials, isolate submissions in a disposable,
secret-free worker with external resource limits, deny tool access and grade returned
values outside the guest. Keep fresh cases private for evaluation.

## Across turns: reuse the helper, not its source as a string

A host that retains only serializable data can tempt an agent to store function
source and later evaluate it. That is a host constraint, not a Code Mode requirement.
Test three turns: define a typed `readLines` helper capturing a root, call it, then
compose it over ranges. Compare resending source with a session that exposes the
committed signature and reuses the helper in a fresh sandbox. Give both arms the
same signature information. Count retransmitted source and verify the ordered read
requests, not just the final summary.

In the proposed session, stage immutable bindings, types, modules and compatible
compiled closures together. Publish only after successful checking and execution.
A failed redefinition must leave the old value **and type** usable. Don't replay
initializers, evaluate stored strings, or retain handles, pending work or grants
through captures. Scope snapshots to a principal and session, bound retained data,
and invalidate incompatible code. Revoke read access before turn three: the helper
must not read. A discarded binding cannot undo an already dispatched write; test
external effects separately with a recording fake, not a live service.
