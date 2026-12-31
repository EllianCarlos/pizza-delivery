---
id: claim-tokens
title: An old attempt cannot affect a new one
blocked_by: []
phase: No stuck jobs
status: merged
---

**What to build:** Each claim has a unique token that is checked on every write.

## Context

**Why:** Retries inside one daemon share a lease identity, so an old attempt can settle a new one. Lease expiry is 19 of 34 recorded retries. Suspend as a trigger is suspected, not shown.

**Decided:** Each claim gets a unique token; every append, heartbeat and release checks it; a heartbeat that finds no lease stops its agent. Required test: two attempts of one stage under the same daemon.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `holder: daemon-<pid>` in `worker_config`, bin/server.rs; `beat` in bin/worker/stage.rs (ignores the heartbeat result); `reap`, `settle` in bin/worker/mod.rs; `claim_stage`, `heartbeat`, `lease_effects` in bin/sqlite_store.rs; `holder` fields in core/store.rs.

**Not in this ticket:** Restarts not counting as failures: `interruptions-are-not-failures`. Pure settlement and one-transaction writes: `pure-settlement`. Startup requeue: `resumable-shipping`.

**Read more:** spec.md "No stuck jobs", "Testing Decisions".

## Acceptance criteria

- [ ] With two attempts under one daemon, the first cannot settle, append or release for the second
- [ ] An agent whose lease is gone is stopped
