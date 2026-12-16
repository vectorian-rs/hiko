# Developer

Follow [AGENTS.md](../../AGENTS.md) and the [development standard](../project/dev-standard.md).
For tracked lifecycle work, resume the [issue cycle](issue-cycle.md) as the assigned worker.

1. Read the relevant contracts, source and tests. Make the smallest coherent change.
2. Test changed behavior. Preserve unrelated work, diagnostics, spans, builtin
   metadata, constructor tags and bytecode unless explicitly changing them.
3. Sync docs and generated files. Verify and fix in scope; return material changes
   to planning. Report acceptance, checks, reviews, CI and blockers
   at the actual head, with the next action.
