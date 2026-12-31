---
id: storage-location
title: Choose where data lives
blocked_by: []
phase: Ground rules
status: parked
---

**What to build:** The owner sets locations for ledger, artifacts, logs, metrics and worktrees, together or one by one.

## Context

**Why:** The main disk had little free space (11 GB). Data sits under one data directory.

**Decided:** Ledger, artifacts, logs, metrics and worktrees each configurable with one shared default; moving is a command that verifies the copy before removing the original; warn at a free-space limit and stop new jobs at a lower one. Owner accepts pointing logs and metrics at another disk.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `data_dir`, `from_lookup`, `db_path` in bin/config.rs; `stage_dir`, `worktree_of` in bin/worker/mod.rs; `scratch_repo`, `record_context` in bin/triage.rs; `artifact` in bin/http.rs.

**Not in this ticket:** Log contents: `live-output-and-logs`. Worktree cleanup: `clean-operations`. Full config file: `one-config`.

**Read more:** spec.md "Storage".

## Acceptance criteria

- [ ] A job runs with its data on a second location
- [ ] A move command verifies the copy before removing the original, and refuses while jobs run
- [ ] Low free space warns, and a lower limit stops new jobs from starting
- [ ] Defaults do not change existing installs
