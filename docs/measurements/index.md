# Measurements

Choose a method for a new run or a report for an earlier result. A previous run does not qualify a new revision.
Historical commands and paths refer to the checkout used for the run, not necessarily to current main.

## Methods and baselines

| Question | Source |
| --- | --- |
| Which calls did the compiler emit? What work did one VM do? | [Call paths and probes](call-paths.md), including the generated fixture table |
| How do I compare elapsed time or check a candidate commit? | [Benchmarks, baselines and the exact-commit gate](performance.md) |
| Why does the JSON comparison fail? | [Historical evaluation protocol](json-reader-evaluation.md). The expected and observed backends differ. Timing is not authorized. |

## Earlier results

| Subject | Reports |
| --- | --- |
| VM | [Filesystem I/O and opcode density](2026-06-vm-performance-investigation.md), [VM profiles](2026-11-vm-performance-review.md) |
| Growth | [Runtime, compiler and libraries](growth-audit.md), [Fiber joins](fiber-join-growth.md) |
| Calls and values | [Saturated curried calls](2026-12-curried-calls.md), [IPv4 membership](ipv4-representations.md) |

## Record a result

1. Put each new measurement report here. Name it `YYYY-MM-DD-subject.md`. Add it to this index.
2. State the question, metric, revision, environment, inputs and commands. Identify the baseline for a comparison.
3. Show the relevant output, units and variation. Explain what the result supports and what it cannot establish.
4. Link to the report from the contract or proposal. Keep fixtures and raw output with their tools.

Keep proposals without results in research. Keep PR verification evidence on the issue or PR.
