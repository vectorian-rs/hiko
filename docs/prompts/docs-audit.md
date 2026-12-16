# Documentation audit

Use the [audit report format](index.md#audit-reports). Review the requested
pages, or sample the documentation by following concrete tasks from the
[documentation index](../index.md). State what you sampled and what you skipped.

1. **Find the answer.** Pick tasks such as configuring a capability, checking a
   language rule or reproducing a VM test. Follow the links as a new contributor
   would. Record where a missing step, ambiguous term or stale index sends the
   reader to the wrong source.
2. **Check the answer.** Compare each material claim with implementation,
   tests and maintained topic docs. Distinguish contracts from design intent,
   experiments and dated snapshots. Identify contradictions, not just age.
3. **Reproduce it.** Check local links, anchors, file paths and instruction
   references. Run safe examples in isolation with their stated prerequisites.
   Check expected failures too. Report unavailable tools or inputs explicitly.
4. **Check maintenance.** Identify duplicated rules likely to drift, generated
   pages edited instead of their sources and missing routes to canonical docs.
   Flag verbosity only when it hides the answer or changes its meaning.

Lead with mistakes that could cause an incorrect implementation, unsafe grant
or false assurance. For each, cite the affected reader task, the faulty text,
contrary evidence and the smallest correction. Report gaps without assigning
an arbitrary grade. Use [docs-writer](docs-writer.md) for authorized edits.
