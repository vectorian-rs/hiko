# V · Agent 3 · Independent verification, read-only

Goal: establish what a fresh user can reproduce. Use the [run rules](index.md#starting-and-stopping-a-run)
and [release audit](../../../prompts/release-audit.md). Run once per assigned PR,
then again on the pinned integrated candidate. Do not change tracked files,
plans, fixtures, PR status or shared caches. Use disposable copies for controls.

1. Fetch the exact target and its base. Record SHAs, OS, toolchain, features,
   policy and cache state. Derive expected results from the public contract
   before comparing with the writer's evidence. Inspect the complete diff.
2. For A or G run the corresponding provider command and change an expected
   error or completion count in isolation. Require detection. Confirm genuine
   admission denial separately from mocked success. Never exercise live clients.
3. For R or S start with an empty project cache. Distinguish missing dependencies
   from policy refusal. Follow documented installation with local fixtures,
   then repeat offline. Compare output, errors, exit codes and absence of side
   effects. Run the linked brief's commands; flag any unexecuted platform or step.
4. For the planning docs check links, assignments, prerequisites, ten initiatives
   and six principles against main and #213. On the integrated candidate repeat
   the user journey and independently inspect [Q evidence](lead-rehearsal.md).
   Do not infer agent effectiveness from a handwritten control.

Post one signed report per target: SHA, acceptance item, command, expected vs
actual, PASS/FAIL/BLOCKED, missing coverage and smallest reproducer. Send findings
to the writer; recheck affected cases after changes. No approval or merge.
