# Project Documentation

Project-level orientation, standards, documentation process, and historical planning.

Start with the [0.8 release plan and agent briefs](release-0.8/index.md) for release work.
The [engineering roadmap](engineering-roadmap.md) describes longer-term proposals.

| File                                                                     | Status                         | Summary                                                                                                                                                                        |
| ------------------------------------------------------------------------ | ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [`project-state.md`](project-state.md)                                   | Snapshot 2026-10-29            | Historical inventory against the refocus on minimal language, bytecode/VM efficiency, and security. Gaps, issue triage and cleanup order. |
| [`whitepaper.md`](whitepaper.md)                                         | Current design intent | One-page outline: focus, principles, plan, non-goals, and links to the detailed docs. |
| [`delivery.md`](delivery.md) | Current workflow standard | One-issue plan/implement/verify loop, approval and merge gates, resumable evidence checkpoints, roles, reviews, and rollout. |
| [`dev-standard.md`](dev-standard.md)                                     | Current workflow standard      | Repository working standards for Rust style, error handling, testing, parser/formatter work, compiler/typechecker work, VM/runtime work, CLI behavior, docs, and git workflow. |
| [`agent-workflow.md`](agent-workflow.md)                                 | Current workflow guidance      | Shared roles and issue-cycle invocation for Codex and Claude Code, with tool-specific behavior applied conditionally. |
| [`how-to-document-hiko.md`](how-to-document-hiko.md)                     | Current documentation guidance | Explains the desired split between whitepaper narrative and definition-style specification, including formal semantics topics still missing.                                   |
| [`bootstrap.md`](bootstrap.md)                                           | Historical/bootstrap           | Original technical bootstrap and staged roadmap. Useful for early design intent, not for current implementation facts.                                                         |
| [`../prompts/language-audit.md`](../prompts/language-audit.md) | Reusable prompt | Test language rules and check whitepaper claims against the implementation. |

## Implementation order

Use the [roadmap](https://github.com/vectorian-rs/hiko/issues/213) for priorities and
individual issues for [plan approval](delivery.md#invariants) and verification.
The [research register](../rnd/index.md) separates [merged 0.8 changes](../rnd/index.md#implemented)
from [0.8 investigations](../rnd/index.md#rd-during-08) and longer-term questions.

## Recommended use

- Start with [`whitepaper.md`](whitepaper.md) for what Hiko is aiming for, then the [topic docs](../index.md#documentation-map) for current behavior.
- Open [`delivery.md`](delivery.md) before planning a change, and [`dev-standard.md`](dev-standard.md) before making code changes.
- Open [`how-to-document-hiko.md`](how-to-document-hiko.md) before adding or reorganizing documentation.
