# Project Documentation

Project-level orientation, standards, documentation process, and historical planning.

| File                                                                     | Status                         | Summary                                                                                                                                                                        |
| ------------------------------------------------------------------------ | ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [`project-state.md`](project-state.md)                                   | Snapshot 2026-10-29            | Current state against the refocus on minimal language, bytecode/VM efficiency, and security, with effects as research. Inventory, gaps, issue triage, cleanup order. |
| [`whitepaper.md`](whitepaper.md)                                         | Current design intent | One-page outline: focus, principles, plan, non-goals, and links to the detailed docs. |
| [`delivery.md`](delivery.md) | Current workflow standard | One-issue plan/implement/verify loop, approval and merge gates, resumable evidence checkpoints, roles, reviews, and rollout. |
| [`dev-standard.md`](dev-standard.md)                                     | Current workflow standard      | Repository working standards for Rust style, error handling, testing, parser/formatter work, compiler/typechecker work, VM/runtime work, CLI behavior, docs, and git workflow. |
| [`agent-workflow.md`](agent-workflow.md)                                 | Current workflow guidance      | Shared roles and issue-cycle invocation for Codex and Claude Code, with tool-specific behavior applied conditionally. |
| [`how-to-document-hiko.md`](how-to-document-hiko.md)                     | Current documentation guidance | Explains the desired split between whitepaper narrative and definition-style specification, including formal semantics topics still missing.                                   |
| [`bootstrap.md`](bootstrap.md)                                           | Historical/bootstrap           | Original technical bootstrap and staged roadmap. Useful for early design intent, not for current implementation facts.                                                         |
| [`../prompts/language-evaluation-prompt.md`](../prompts/language-evaluation-prompt.md) | Reusable prompt                | Prompt for skeptical grading of Hiko correctness, performance, and safety.                                                                                                     |

## Implementation order

Work through milestones in order and each row from left to right. See the
[roadmap](https://github.com/vectorian-rs/hiko/issues/213) for current status.
Priorities do not replace [plan approval](delivery.md#invariants) or add hard dependencies.

| Milestone | Work in priority order |
|---|---|
| 1. Runtime integrity | [#303](https://github.com/vectorian-rs/hiko/pull/303) Threaded runtime organization → [#314](https://github.com/vectorian-rs/hiko/issues/314) Stack-safe decoding |
| 2. Explicit authority and resource contracts | [#310](https://github.com/vectorian-rs/hiko/issues/310) Restrict internal builtin imports → [Native extension resource contracts](../rnd/native-extension-contracts.md) → [#281](https://github.com/vectorian-rs/hiko/issues/281) Complete structured library outcomes |
| 3. Language correctness | [#315](https://github.com/vectorian-rs/hiko/issues/315) Constrained integer ranges → [#312](https://github.com/vectorian-rs/hiko/issues/312) Consistent public type names → [#316](https://github.com/vectorian-rs/hiko/issues/316) Numeric API migration |
| 4. Language usability | [#302](https://github.com/vectorian-rs/hiko/issues/302) Immutable dictionary → Fixed-size collections → More precise numeric inference |

Use [PR #323](https://github.com/vectorian-rs/hiko/pull/323) for the range design and its
phase 1 implementation. Keep API migration separate: it needs both #310 and #315 merged.
Fixed-size collections and more precise inference are research topics, not part of #315.

## Recommended use

- Start with [`whitepaper.md`](whitepaper.md) for what Hiko is aiming for, then [`project-state.md`](project-state.md) for where it stands.
- Open [`delivery.md`](delivery.md) before planning a change, and [`dev-standard.md`](dev-standard.md) before making code changes.
- Open [`how-to-document-hiko.md`](how-to-document-hiko.md) before adding or reorganizing documentation.
