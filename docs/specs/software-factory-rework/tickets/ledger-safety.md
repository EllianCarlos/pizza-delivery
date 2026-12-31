---
id: ledger-safety
title: Ledger migrations, backup and check
blocked_by: []
phase: No stuck jobs
status: ready-for-agent
---

**What to build:** Upgrades migrate the ledger, and backups are complete.

## Context

**Why:** `user_version` is 0 and three `ALTER TABLE` errors are discarded. An unknown event kind breaks timelines and can block all claims. Copying only the main file lost 109 events and one job. Replay found two jobs whose table state disagrees with events.

**Decided:** Schema version, ordered migrations, refuse a newer schema clearly; backup with SQLite's backup mechanism; a check comparing events with the jobs table, with rebuild. Events stay append-only; old events never edited. One fixture per past schema plus a replay of a cleaned real ledger.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `open`, `project`, `claim_stage`, `events_since` in bin/sqlite_store.rs; `next_state`, `apply` in core/job.rs; `EventPayload` in core/event.rs.

**Not in this ticket:** Health command: `doctor`. Moving data: `storage-location`.

**Read more:** spec.md "No stuck jobs", "Testing Decisions".

## Acceptance criteria

- [ ] Each past schema migrates in a test
- [ ] A backup taken during writes includes every committed event
- [ ] A check command reports differences between events and the jobs table and can rebuild it
- [ ] An unknown event kind does not block other jobs
