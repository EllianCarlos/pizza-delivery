---
id: pause-everything
title: Pause everything
blocked_by: [merge-exact-commit]
phase: Safe merging
status: ready-for-agent
---

**What to build:** One command or button stops all new work and external effects, and another resumes it.

## Context

**Why:** There is no pause or drain, only per-job cancel and daemon stop; auto-merge is an environment variable read at startup.

**Decided:** One command stops all new work and external effects and another resumes; it survives restart; web, TUI and CLI; checked again just before each push and merge. New job state `paused` holds no lease. Each action is a ledger event with an actor.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `Request` in core/api.rs; `next_claim` in core/stage.rs; `claim_stage` in bin/sqlite_store.rs; `ship`, `merge_outcome` in bin/worker/ship.rs; `dispatch` in bin/server.rs.

**Not in this ticket:** Cancel before merge: `merge-exact-commit` (first). Pause, resume, retry of one job: `steer-jobs`.

**Read more:** spec.md "Owner control", "Other safety".

## Acceptance criteria

- [ ] No stage starts, and nothing is pushed or merged while paused
- [ ] The pause survives a restart
- [ ] It works in the web UI, TUI and CLI
