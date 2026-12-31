# Factory rework tickets

Start with the [handoff](README.md). A ticket can start once its dependencies are merged.

## Ground rules

| Ticket | Status | Depends on |
| --- | --- | --- |
| [Add an agent by filling in one definition](tickets/agent-definitions.md) | merged | None |
| [Agent instructions, code style and philosophy](tickets/agent-instructions.md) | merged | None |
| [One end-to-end test of the whole factory](tickets/factory-end-to-end-test.md) | merged | None |
| [Choose where data lives](tickets/storage-location.md) | parked | None |

## Safe merging

| Ticket | Status | Depends on |
| --- | --- | --- |
| [End a job that is already done, and never ship a lone spec](tickets/already-done.md) | ready-for-agent | [factory-end-to-end-test](tickets/factory-end-to-end-test.md) |
| [Cancel really stops a job](tickets/cancel-stops-work.md) | building | [claim-tokens](tickets/claim-tokens.md) |
| [Notice sensitive changes, even when renamed](tickets/diff-facts.md) | rejected | [factory-end-to-end-test](tickets/factory-end-to-end-test.md) |
| [Local API accepts only known hosts](tickets/known-hosts.md) | merged | None |
| [Merge check with a replaceable classifier](tickets/merge-check.md) | ready-for-agent | [readable-reviews](tickets/readable-reviews.md), [merge-exact-commit](tickets/merge-exact-commit.md), [diff-facts](tickets/diff-facts.md) |
| [Merge only the reviewed commit](tickets/merge-exact-commit.md) | ready-for-agent | [factory-end-to-end-test](tickets/factory-end-to-end-test.md), [cancel-stops-work](tickets/cancel-stops-work.md) |
| [Pause everything](tickets/pause-everything.md) | ready-for-agent | [merge-exact-commit](tickets/merge-exact-commit.md) |
| [Reviews that cannot be misread](tickets/readable-reviews.md) | merged | None |

## No stuck jobs

| Ticket | Status | Depends on |
| --- | --- | --- |
| [An old attempt cannot affect a new one](tickets/claim-tokens.md) | merged | None |
| [Install, deploy and cleanup that work](tickets/clean-operations.md) | ready-for-agent | [interruptions-are-not-failures](tickets/interruptions-are-not-failures.md), [storage-location](tickets/storage-location.md) |
| [Restarts are not agent failures](tickets/interruptions-are-not-failures.md) | ready-for-agent | [claim-tokens](tickets/claim-tokens.md) |
| [Ledger migrations, backup and check](tickets/ledger-safety.md) | ready-for-agent | None |
| [Decide what happens next in the core](tickets/pure-settlement.md) | ready-for-agent | [claim-tokens](tickets/claim-tokens.md), [factory-end-to-end-test](tickets/factory-end-to-end-test.md) |
| [Shipping survives a crash](tickets/resumable-shipping.md) | ready-for-agent | [pure-settlement](tickets/pure-settlement.md), [merge-exact-commit](tickets/merge-exact-commit.md) |
| [Add a workflow by filling in one definition](tickets/workflow-definitions.md) | ready-for-agent | [pure-settlement](tickets/pure-settlement.md), [agent-definitions](tickets/agent-definitions.md) |

## Proof

| Ticket | Status | Depends on |
| --- | --- | --- |
| [Every criterion has a check and a result](tickets/checked-criteria.md) | ready-for-agent | [readable-reviews](tickets/readable-reviews.md), [factory-end-to-end-test](tickets/factory-end-to-end-test.md) |
| [Add codex as an agent](tickets/codex-agent.md) | ready-for-agent | [agent-definitions](tickets/agent-definitions.md) |
| [A new agent fixes what the verifier rejected](tickets/fix-with-new-agent.md) | ready-for-agent | [readable-reviews](tickets/readable-reviews.md), [verify-command](tickets/verify-command.md), [mixed-reviewers](tickets/mixed-reviewers.md) |
| [Prefer a different model for review](tickets/mixed-reviewers.md) | ready-for-agent | [codex-agent](tickets/codex-agent.md), [readable-reviews](tickets/readable-reviews.md) |
| [The daemon runs the verify command](tickets/verify-command.md) | ready-for-agent | [pure-settlement](tickets/pure-settlement.md) |

## Audit

| Ticket | Status | Depends on |
| --- | --- | --- |
| [Audit card for every finished job](tickets/audit-card.md) | ready-for-agent | [intent-and-choices](tickets/intent-and-choices.md), [verify-command](tickets/verify-command.md) |
| [Record intent and choices](tickets/intent-and-choices.md) | ready-for-agent | [pure-settlement](tickets/pure-settlement.md) |
| [Learn the owner](tickets/owner-profile.md) | ready-for-agent | [audit-card](tickets/audit-card.md), [memory-stores](tickets/memory-stores.md) |
| [Wait for the owner when the request asks for a review](tickets/review-first.md) | ready-for-agent | [intent-and-choices](tickets/intent-and-choices.md), [steer-jobs](tickets/steer-jobs.md) |
| [Undo a merged job](tickets/undo-a-job.md) | ready-for-agent | [audit-card](tickets/audit-card.md), [resumable-shipping](tickets/resumable-shipping.md) |

## Token truth

| Ticket | Status | Depends on |
| --- | --- | --- |
| [Show what changes cost](tickets/cost-metrics.md) | ready-for-agent | [real-usage](tickets/real-usage.md) |
| [Stop a run at its limit](tickets/live-limits.md) | ready-for-agent | [real-usage](tickets/real-usage.md), [pure-settlement](tickets/pure-settlement.md) |
| [Record real usage for every agent](tickets/real-usage.md) | verifying | [agent-definitions](tickets/agent-definitions.md) |

## Less waste

| Ticket | Status | Depends on |
| --- | --- | --- |
| [Agents load only what a stage needs](tickets/lean-sessions.md) | ready-for-agent | [real-usage](tickets/real-usage.md) |
| [Check git and access before spending tokens](tickets/preflight.md) | ready-for-agent | [factory-end-to-end-test](tickets/factory-end-to-end-test.md) |
| [Do quick things quickly](tickets/quick-track.md) | ready-for-agent | [already-done](tickets/already-done.md), [verify-command](tickets/verify-command.md), [workflow-definitions](tickets/workflow-definitions.md) |
| [Extra skills for long jobs](tickets/skills-on-demand.md) | ready-for-agent | [lean-sessions](tickets/lean-sessions.md) |

## Owner control

| Ticket | Status | Depends on |
| --- | --- | --- |
| [Steer a job while it runs](tickets/steer-jobs.md) | ready-for-agent | [resumable-shipping](tickets/resumable-shipping.md), [pause-everything](tickets/pause-everything.md) |
| [Pass the UI acceptance test](tickets/ui-acceptance.md) | ready-for-agent | [steer-jobs](tickets/steer-jobs.md), [undo-a-job](tickets/undo-a-job.md), [owner-profile](tickets/owner-profile.md), [cost-metrics](tickets/cost-metrics.md), [explain-decisions](tickets/explain-decisions.md), [live-output-and-logs](tickets/live-output-and-logs.md), [working-sandbox](tickets/working-sandbox.md), [quick-track](tickets/quick-track.md), [review-first](tickets/review-first.md) |

## Observability

| Ticket | Status | Depends on |
| --- | --- | --- |
| [One command that checks everything](tickets/doctor.md) | ready-for-agent | [ledger-safety](tickets/ledger-safety.md), [storage-location](tickets/storage-location.md) |
| [Explain models and failures](tickets/explain-decisions.md) | ready-for-agent | [pure-settlement](tickets/pure-settlement.md) |
| [Live output and durable logs](tickets/live-output-and-logs.md) | ready-for-agent | [storage-location](tickets/storage-location.md) |

## Personalization

| Ticket | Status | Depends on |
| --- | --- | --- |
| [Memorize the way the owner uses engram and mnemon](tickets/memory-stores.md) | ready-for-agent | [agent-definitions](tickets/agent-definitions.md) |
| [One checked config file](tickets/one-config.md) | ready-for-agent | [storage-location](tickets/storage-location.md) |

## Learning

| Ticket | Status | Depends on |
| --- | --- | --- |
| [Learn from outcomes](tickets/outcome-reports.md) | ready-for-agent | [cost-metrics](tickets/cost-metrics.md), [audit-card](tickets/audit-card.md) |

## Sandbox

| Ticket | Status | Depends on |
| --- | --- | --- |
| [Mark outside text and hide secrets](tickets/untrusted-text.md) | ready-for-agent | [pure-settlement](tickets/pure-settlement.md) |
| [A sandbox that works, with an opt-out](tickets/working-sandbox.md) | ready-for-agent | [live-output-and-logs](tickets/live-output-and-logs.md), [one-config](tickets/one-config.md) |
