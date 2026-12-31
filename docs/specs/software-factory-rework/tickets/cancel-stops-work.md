---
id: cancel-stops-work
title: Cancel really stops a job
blocked_by: [claim-tokens]
phase: Safe merging
status: building
---

**What to build:** Cancelling a job stops its agent within seconds, and nothing is pushed, opened or merged afterwards.

## Context

**Why:** found by reading the code: a job cancelled during its last stage can still push, open a PR and merge. (Corrected 2026-12-31: the running agent is already stopped today, through `stop_running_stage` in `server.rs`; an existing test proves it.)

**Decided:** the owner asked for this to be fixed first (2026-12-31). Keep the worktree and the work done so far. An effect that already happened, such as a push or an open PR, is reported and not undone here.

**Starting points** (as of 1302039): `cancel` in the binary's `handler.rs`; `settle`, `deliver` and `cancelled` in `worker/mod.rs`; `ship` in `worker/ship.rs`; the agent wait loop in `agent.rs`. Ticket `claim-tokens` adds `Claim::stop_agent`, which kills an agent and its children.

**Not in this ticket:** merging only the reviewed commit: `merge-exact-commit`. Pausing all jobs: `pause-everything`. Crash recovery while shipping: `resumable-shipping`.

**Read more:** spec.md "Other safety".

## Acceptance criteria

- [ ] Cancelling stops the running agent and its child processes within a few seconds, in every stage
- [ ] A job cancelled in its last stage never pushes, opens a PR or merges
- [ ] Cancel is checked again right before push, PR creation and merge, and it interrupts the CI wait
- [ ] The job ends as cancelled, holds no lease, keeps its worktree and starts no retry or memory write
- [ ] If something was already pushed or opened, the owner is told what and where
- [ ] Cancel works the same from the CLI, TUI and web UI
