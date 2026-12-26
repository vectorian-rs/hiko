# Hiko 0.8 release plan

Target: a reader can run a typed script, see a useful result and verify what
happens when the input is wrong or authority is missing. Ship evidence for
current behavior, not promises about the [ten engineering initiatives](../engineering-roadmap.md).

[Live status and handoffs: #213](https://github.com/vectorian-rs/hiko/issues/213).
This is the planning snapshot at [9be468d](https://github.com/vectorian-rs/hiko/commit/9be468d56ace4e6537da7c24465f17a4e02e6f4b), not a second issue queue.
The two open milestone issues are #272 and #273. The presentation work below
is proposed for 0.8; it does not add ten implementation commitments.

## Starting point

| Work | Status at baseline | Next evidence |
| --- | --- | --- |
| Runtime and authority | Merged: stack-safe decoding #330, extension admission #334, sealed sources #354 | Rehearse offline relocation and denial on the candidate. |
| Language and libraries | Merged: records #290, integer ranges #323, Dict #367, names #394, outcomes #282/#304/#375 | Check integrated behavior, not just signatures. |
| Library follow-ups | Merged: reference #420, feature tests #421, callback order #424, inventory #425 | Match 592 entries in 44 modules to executable checks. |
| [#272](https://github.com/vectorian-rs/hiko/issues/272) | Open, aggregate A1–A8 not signed off | Reconcile provider cases, remaining owners and stdout #410. |
| [#273](https://github.com/vectorian-rs/hiko/issues/273) | Blocked by #272 | Decide scope; the validated ID example #384 is not the S3 pilot. |
| Integrated CI | Incomplete: [two macOS jobs cancelled before execution](https://github.com/vectorian-rs/hiko/actions/runs/51345491683) | Require actual passing jobs on the candidate. |

## Run order

| ID | Proposed owner and brief | Entry → completion |
| --- | --- | --- |
| P | [Pi: reconcile and plan](lead.md) | Check merged evidence, identify gaps and prepare leaf issues. |
| A / G | [Agent 1: AWS](agent-1-aws.md) / [Agent 2: GitHub](agent-2-github.md) | Separate approved test issues → two independently verified merges; not #272 sign-off. |
| L | [Pi: library and domain decisions](lead-library.md) | Integrated A1–A8 → #273 scope decision and delivery or explicit maintainer deferral. |
| S / R | [Agent 2: showcase](agent-2-showcase.md) / [Agent 1: README](agent-1-readme.md) | Approved presentation issues → tested offline examples and an accurate first run. |
| V | [Agent 3: independent verification](agent-3-verify.md) | Once per PR head, then once on the integrated candidate. |
| Q | [Pi: rehearsal and decision](lead-rehearsal.md) | Candidate evidence → go/no-go recommendation to the maintainer. |

A and G may run in parallel. S and R can use already merged examples in parallel;
if R needs a new S file, merge S first. Never stack PRs. V runs alongside each
review, not only after the release work. A writer finishes one task before another.

## Starting and stopping a run

These briefs give context, not authority. Follow [delivery](../delivery.md) and
the [issue cycle](../../../prompts/issue-cycle.md). Read the current leaf issue,
comments and checkpoint, fetch main, confirm the approved revision, assignment,
merged dependencies and exact heads. If absent or inconsistent, stop and tell Pi.
Use an isolated checkout, target and cache. No live provider calls or user credentials.

For writers: one focused PR per issue. Run simplify, the six audits, focused
checks and applicable workspace checks in #213, then code-review. Resolve
in-scope failures and obtain independent verification and green CI at the final
head. Record commands, results, limitations and the next action on GitHub.
Stop at Ready; only the maintainer merges. No brief authorizes a VM gate,
a milestone change, a tag or publication.

## Serial status updates

Pi updates the leaf checkpoint first, then one row at a time in #213. Before
each update re-read the issue, comments, labels, PR head and main. Preserve
intervening evidence. Use the actual stage plus any blocker; Ready is not merged.

    ID | owner | issue/rev | stage or verdict | PR/head | evidence | blocker/next

For delivery, verify the reviewed head, merge commit on main and acceptance before
recording Merged. Keep missing integrated checks visible. For a read-only run,
record PASS, FAIL or BLOCKED and the tested SHA, not a fictional merge. A changed
head reopens affected checks. Resume from #213 and the linked issue, not this snapshot.
