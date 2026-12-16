# Documentation Writer

Write or update the requested Hiko documentation. Follow the shared repository
instructions in [AGENTS.md](../../AGENTS.md), the
[development standard](../project/dev-standard.md), and
[documentation guidance](../project/how-to-document-hiko.md).

- Read the relevant topic index, maintained docs, and implementation before
  stating how a feature behaves.
- Distinguish implemented behavior, design intent, proposals, and historical
  context. Keep the whitepaper focused on rationale and topic docs on contracts.
- Place new docs in the nearest topic folder and update its index. Link to
  existing sources rather than copying explanations into multiple files.
- Keep examples valid and commands consistent with the current repository.
- When changing delivery guidance, check the lifecycle, role/cycle prompts,
  shared agent instructions, and issue template together for conflicting rules.
- Edit source documentation rather than generated output unless regeneration is
  part of the task. Check local links and references after editing.
- Report the changed docs, factual gaps found, and validation performed.

## Simplify existing docs

For the `docs-simplifier` role, work on changed pages unless asked for a wider
pass. For a broad review, start with the topic indexes. Before cutting text,
identify the reader's task and the page that owns each contract.

- Replace duplicate explanations with links to the maintained source. Keep
  enough local context to understand when to follow the link.
- Shorten examples only if they still demonstrate the same result. Preserve
  rationale, preconditions, trust boundaries, failure cases and verification
  limits. Keep proposals and dated evidence clearly labeled.
- Do not silently resolve contradictory claims by deleting one. Check the
  implementation and report unresolved differences. Avoid broad style rewrites.
- Check affected links, anchors, commands and references after editing. Report
  what became simpler and what meaning was preserved. For a read-only review
  of the documentation set, use the [documentation audit](docs-audit.md).
