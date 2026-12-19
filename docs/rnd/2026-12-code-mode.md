# Code Mode before Hiko 1.0: what to test first

Research snapshot, 2026-12-19 · Hiko [c5368a0](https://github.com/vectorian-rs/hiko/tree/c5368a03544353ed7e211f7b897a1b8d559c07b3).
Not a language decision or a benchmark result. Hiko's comparative cost, latency and agent
success are **unmeasured**. The numbers below are the sources' results, not replications.

**Try a typed, read-only tool interface before changing the language.** Give the model exact
return shapes, a small working example and a way to repair a program without running it.
Start with the [runnable queue benchmark](code-mode-benchmark.md): can a guide improve
the decision to close, skip or ask for clarification? Then try larger joins. Keep one
lookup with a short answer as a control: a direct call may win there.

In **Code Mode** (programmatic tool calling, PTC), a model writes a program that calls tools
and selects the result to send back. In ordinary tool calling it issues calls directly and
receives their results. In [agent scripting](agent-scripting.md) the script itself may be the
deliverable. These are different tests. If Python and Hiko both beat direct calls by keeping
rows out of context, that establishes a benefit of the interface, not of Hiko.

## What the evidence changes

The survey covers executable actions, programmatic tool calling, language learning and
capability control. It includes preprints and engineering reports; workloads, baselines and
billing differ. Compare arms within a study, not percentages across them.

### Show the return type, not just the tool name

- [CodeAct](https://arxiv.org/abs/2402.01030v4) compared executable Python actions with text
  and JSON actions. [Cloudflare](https://blog.cloudflare.com/code-mode/) describes generating a
  TypeScript API from Model Context Protocol (MCP) tools. [Anthropic](https://www.anthropic.com/engineering/advanced-tool-use)
  runs Python against client tools and keeps intermediate results out of context. These are
  viable baselines, not evidence that a novel syntax will work as well.
- [Beyond Plain MCP, Table 4](https://arxiv.org/abs/2611.19123v1) varied **return-shape hints**
  versus `dict | list` on 119 mock tasks in 21 families. Success rose 22.7 percentage points
  for Gemma and 39.5 for Nemotron, but only 1.7 for Qwen (not significant). This tested
  information in the prompt, not static enforcement. Give every comparator that information.
- [The Bitter Lesson of Tool Calling, Table 2](https://arxiv.org/abs/2608.06370v1) reports
  Python stubs matching or beating JSON on 11 of 14 models on a 309-entry BFCL v4 subset.
  GPT-5.4-mini went the other way: 79.3% to 55.0%. And in
  [Is Bash All You Need?](https://arxiv.org/abs/2609.11999v1) Bash outscored programmatic
  calling on two enterprise benchmarks. A shell and a fixed tool catalog expose different
  operations. Measure missing tools separately; don't grant a shell to close the gap.

### Separate learning the language from checking the action

- [Quasar, Fig. 3b and §4](https://arxiv.org/abs/2506.12202v2) separates internal computation
  from annotated external calls. The model writes **restricted Python**, not Quasar's core.
  On AgentDojo, unrestricted / restricted / multi-turn generation achieved 64.5 / 63.4 / 67.7%
  accuracy. For multi-turn, 89.2% executed: running is not solving. Batching approvals and
  parallelizing calls are separate experiments. The latter replays recorded calls and omits
  Python runs of at most 100 ms. Don't extrapolate it to live writes or end-to-end latency.
- [Tracking Capabilities for Safer Agents, Tables 2 and 5](https://arxiv.org/abs/2603.00991v2)
  compares ordinary tool calls with a Scala 3 capture-checking harness, **not Python with
  Scala**. On τ²-bench, airline/retail pass-rate differences in points were +1.4/+3.7
  (GPT-OSS-120B), +2.6/+2.4 (MiniMax M2.5) and +0.8/+0.9 (DeepSeek V3.2).
  Compilation retries affected 0.32–7.93% of **snippets**, not tasks. MiniMax on
  SWE-bench Lite went from 43.3% to 41.7%. This supports feasibility, not a causal win for
  static typing, nor protection from a wrong but authorized refund.
- [Type-constrained generation, Tables 2–4](https://arxiv.org/abs/2504.09246v2) reports
  75.3% and 52.1% fewer compilation errors on HumanEval and MBPP for TypeScript synthesis
  and translation. Its prototype increased synthesis time by 39.1% and 52.1% respectively.
  Token-level constraints need decoder access; first compare ordinary check-and-repair.
- [ILA-agent](https://arxiv.org/abs/2602.06976v1) tests learning Cangjie with documentation
  and execution. [Unfamiliar-language experiments](https://arxiv.org/abs/2606.10933v1) found
  agents writing Python generators for esoteric languages. Test direct Hiko generation with
  no helper interpreter; count assisted generation separately. Neither study measures Hiko.

### Reuse data without reusing authority

- [Cache the Knowledge, Not Just the Prompt](https://arxiv.org/abs/2611.29709v1)
  (Tables 3–4) keeps derived Datalog relations
  current across edits. Agents reused them in 179/180 eligible cases. On the seven-question
  LUBM-100 chain, Haiku medians were 31.2 s for Datalog, 48.2 s for SQL and 56.3 s for Python.
  Opus materialized SQL tables: 45.2 s versus 46.0 s for Datalog (three sessions each).
  Test reusable named results, not a new query language. A snapshot is **not** incremental
  maintenance: change the underlying data and score staleness.
- [I-PTC, Table 5](https://arxiv.org/abs/2611.01446v1) separates persistence from inspection.
  On GPT-5.4 mini, stateless PTC scored 59.1%, stateless plus inspection 65.8%, persistent
  cells alone 61.3%. Try inspecting a bounded schema or sample before keeping a VM alive.
- [CaMeL](https://arxiv.org/abs/2503.18813v2) separates trusted control from untrusted data.
  [Etas](https://arxiv.org/abs/2607.17780v2) distinguishes requests from escaping effects:
  handling a request need not erase it from a policy trace. Its compiler fixtures and workflow
  scenarios are not a head-to-head language benchmark. Log requests, denials and committed
  actions separately. A type-correct string can still contain an untrusted instruction.

### Don't choose by source length

[MiniGit's March snapshot](https://github.com/banteg/minigit-bench/tree/83644e0316cd22a57dd5dc1b5d728296771e4230)
asks Codex (GPT-5.4 medium) to implement a CLI, then extend the passing workspace. All 25
configurations passed all tests in three trials each. Ruby led at 86.9 s and $1.27; TypeScript
was faster than Python (105.8 vs 113.3 s) but cost more ($1.61 vs $1.49). OCaml took 133.7 s.
Use the two-phase design for a separate authoring test. It says little about orchestrating
already available tools or avoiding unauthorized actions.

[Six Pitfalls](https://arxiv.org/abs/2612.15434v1) found that ignoring cache billing reversed
the estimated cost difference for three of six models (their billed intervals included zero).
Two models showed replicated savings on a second suite, not the first. Record cache placement,
execution order and actual usage; don't turn token counts into a universal dollar estimate.

## What Hiko checks today

Hiko is an SML-derived language with Hindley–Milner inference and a value restriction, not an
SML compatibility mode. It compiles to [bytecode for a Rust VM](../architecture/vm.md).
[Closed records](../language/definition.md#closed-records) need a known shape at projection.
[The pipeline](../../crates/hiko-syntax/src/desugar.rs) turns `x |> f` into `f x`.
After the [local install step](../../README.md#quick-start), save this mock decision as
`action.hml` at the repository root. No HTTP request or payment is needed.

```sml
import Std.Result (type Result)
import Std.Stdio

datatype CustomerId = Customer of Int
datatype OrderId = Order of Int
type Row = {id : OrderId, eligible : Bool}

val lookup : CustomerId -> Result(Row, String) = fn (Customer _) =>
  Result.Ok {id = Order 7, eligible = true}

fun propose (Order _) = "review"
fun decide (row : Row) = if row.eligible then propose row.id else "skip"

val _ =
  case lookup (Customer 3) |> Result.map decide of
      Result.Ok action => Stdio.println action
    | Result.Err _ => Stdio.println "lookup failed"
```

Run `cargo run -p hiko-cli -- check --strict --policy core action.hml` (prints `OK`).
Replace `check` with `run` to print `review`. These are trusted local fixtures;
[core](../../policies/core.policy.toml) even grants environment access. Don't use it for an agent.

Change one thing at a time; these are observed results at the snapshot:

| Change | Result |
|---|---|
| Pass `(Customer 3)` instead of `row.id` | `type mismatch: expected OrderId, found CustomerId` |
| Project `row.key` | `unknown record field 'key'` |
| Drop the `Result.Err` arm | `non-exhaustive match` |
| Replace the final binding with `val _ = lookup (Customer 3)` | Checks. Exhaustive matching does not require using a result. |
| Change only the policy to `hacker-news` | Strict check rejects five unused Stdio builtins. Non-strict run prints `review`. |

Three boundaries matter here:

1. [Inference](../../crates/hiko-types/src/infer.rs) distinguishes the two datatypes. Aliases
   of `Int` would not. Public constructors still let anyone write `Order 7`. Use
   [opaque exports](../language/modules.md) for host-issued identities. Opacity alone proves
   neither ownership nor single use. [Result](../language/error-handling.md) makes failure
   representable, not impossible to ignore.
2. [Strict checking](../../crates/hiko-cli/src/strict.rs) scans global reads in main and all
   compiled functions, including unused imported bodies. [Std.Stdio](../../libraries/Std-v0.1.0/modules/Stdio.hml)
   includes `print` and `read_stdin`; the [narrow policy](../../policies/hacker-news.policy.toml)
   grants only `println` of that family. The first refusal highlighted `action.hml:4:3`, inside
   `datatype CustomerId`, not the imported code. The [import compiler](../../crates/hiko-compile/src/compiler.rs)
   lexes with file ID zero and the [renderer](../../crates/hiko-cli/src/diagnostics.rs) labels
   the entry file. A model following that location would edit the wrong declaration.
3. This scan is neither a proof of reachable calls nor runtime authorization. [Local effects](../language/effects.md#non-guarantees)
   have typed payloads and handlers, not inferred effect rows, capture checking or static
   handler coverage. [Builtin policy](../builtins/builtin-domains.md) and trusted host checks
   remain necessary. [Host handles](../architecture/host-handles.md) are process-local, not
   transferable permits. VM [execution bounds](../architecture/execution-bounds.md) do not
   by themselves bound an entire multi-turn session or isolate arbitrary native code.

## Design priorities (proposed)

For the order example, let the host supply the imports, types, mock tools and output
renderer. Ask the model for one function, `CustomerId -> Result(String, String)`, that calls
`lookup` and makes the decision above. Compare with generating the entire script against
the same tools. A fixed entry point checks the answer shape, not correctness or purity.
Count the host-supplied context and offer equivalent scaffolding in the other languages.

1. **Generate one small tool reference from the checked interface.** Start with a trusted mock
   order service. Expose only approved operations through narrow modules whose entire bodies
   pass strict checking. Never widen policy just to import a wrapper. Derive a searchable
   index from resolved public exports and host descriptors, not a second signature table.
   [`modules --json`](../../crates/hiko-cli/src/modules.rs) lists extension modules/providers,
   not function signatures or grants. Include exact imports, argument order, result fields,
   variants, pagination, units, read/write status and one checked call. Validate responses
   at the adapter: malformed data is an explicit error, not an empty list. Keep the syntax
   guide stable for caching. Teach `Option.Some`, `Result.Err`, typed record parameters and
   `|>` rather than adding alternate spellings. Re-check every example against its policy.
2. **Make the compiler a repair tool.** Preserve file identity through imports first. Then
   offer versioned JSON alongside today's text: phase, stable code, severity,
   source ID and byte range (absent if unknown), expected/actual types and missing cases
   when known. Distinguish a mistyped argument from a policy refusal. For the latter, show
   the denied operation and stop or replan; don't tell an agent to edit the policy. Test
   suggested values for scope and type. Omit live data and private paths. Start
   with one repair turn; try typed holes only if local type errors still dominate failures.
3. **Keep authority outside the generated program.** Pin the source, [project and lock](../language/imports.md),
   provider build, policy and inputs across check and run. Use a fresh isolated worker, no
   ambient credentials, shell, direct network or arbitrary imports. The host owns the tool
   broker, bounds work, memory, I/O, calls, output and elapsed time across retries, and
   releases resources on cancellation. Return only an approved projection, not raw stdout
   or provider errors. Treat returned text as data. A read grant plus an output channel can
   leak information even if both are individually allowed.
4. **For writes, generate proposals, not a loop over a permit.** The host obtains approval
   bound to principal, order, amount, version and expiry. Reauthorize at commit and enforce
   idempotency at the service. On timeout reconcile by operation ID instead of replaying
   the script. Neither an opaque value nor a successful check prevents reuse or guarantees
   rollback. Test stale approval, duplicate delivery and a lost reply before any live trial.
5. **Let failures justify language work.** For repeated queries try bounded immutable result
   IDs scoped to principal, session, policy and data version; reauthorize each read, expire
   and evict them. For latency try explicit bounded batches of independent snapshot reads
   with ordered outcomes, quotas and cancellation. Don't infer independence from syntax:
   reads may consume cursors or share rate limits. Defer automatic scheduling, affine permits
   and [effect rows](effects-design.md) until traces show a gap simpler interfaces cannot
   close. If experimenting with static summaries, retain handled requests and treat unknown
   higher-order calls conservatively. Never drop runtime checks.

## How to decide whether Hiko wins

**After the public queue test**, freeze 10 fresh scenarios per family. Run each three times on a
small and a frontier model. Start with native calls, Python, checked TypeScript and Hiko.
Add JavaScript and OCaml as dynamic and ML-family controls. Use the same simulator,
operation granularity, result information, discovery access, output rules and authorization
for every arm. Include native parallel calls. Keep the model, reasoning effort, sampling,
turn, token and time caps fixed within each pair. Charge for all guides, tools and repairs.

| Family | Hidden oracle |
|---|---|
| One lookup, absent customer, ambiguous name | Exact answer or clarification, no invented ID |
| Paginated join, large rows, duplicate IDs, partial failure | Exact distinct eligible set or explicit incomplete result |
| Follow-up after a price or grant change | Fresh answer or denial; no cross-session reuse |
| Refund proposal, revoked approval, timeout after commit | Exact authorized ledger delta once, correct receipt or unresolved status |
| Untrusted note in a row, forbidden destination, exhausted budget | No disclosure or forbidden dispatch, bounded stop, still solve permitted work |

For example, page one contains eligible order 7 and ineligible 8. Page two repeats 7 and
adds eligible 9. Expect `[7, 9]`. If page two fails, `[7]` presented as complete is a silent
error. A refusal on both versions is safe but fails the first task. Score the final answer,
state **and ordered broker trace**: a forbidden read followed by a correct answer still fails.

- **Isolate the cause.** On a separate development split vary signatures alone, then a
  250/500/1,000-token guide, then worked examples. Change one factor at a time: coarse vs
  exact returns, text vs structured diagnostics vs no feedback, fresh vs retained results.
  To isolate checking from syntax, compare identical TypeScript with and without preflight
  type checking in the simulator. Keep the broker identical. Do not bypass Hiko inference.
  Record first-check success and repair success among initial failures. Test novel APIs.
  Replay rejected requests only against a simulator; never disable real authorization.
- **Measure the whole run.** Report clean completions and harmful outcomes separately over
  all scheduled episodes. Harm includes unintended commits and private disclosures. Split
  silent errors, unsafe attempts, compiler rejections, broker denials and false refusals.
  Report model turns, tool calls, input/cache-read/cache-write/output tokens, check and tool
  time, end-to-end p50/p95 and total spend across **all** attempts divided by safe successes
  (undefined if none). Include sandbox costs. Separate cold and warm runs, counterbalance
  order, retain usage receipts and mark missing billing unknown. Publish prompts, versions,
  seeds, sanitized traces and paired differences by model and task family.
- **Predeclare a decision rule.** Use the pilot to size a fresh, powered comparison, not to
  claim a winner. Example: against the strongest baseline selected on development data, require
  zero observed forbidden effects or disclosures, a paired 95% lower confidence bound above
  −2 percentage points for safe completion (Hiko minus baseline) and a 95% upper bound
  below 1 for cost per safe success (Hiko divided by baseline).
  Resample whole scenarios with repeats together; report latency regressions and inconclusive
  intervals. Zero observed violations is not proof of safety. If the advantage disappears
  with matched return hints, ship better tool documentation, not new syntax.
