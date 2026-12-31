---
id: pure-settlement
title: Decide what happens next in the core
blocked_by: [claim-tokens, factory-end-to-end-test]
phase: No stuck jobs
status: ready-for-agent
---

**What to build:** A pure function turns a timeline and a verdict into a list of actions, and the worker carries them out.

## Context

**Why:** A crash after `stage-succeeded` but before delivery leaves a job queued forever (reproduced by probe). Core returns no effects, though design and ADR 0001 promise them.

**Decided:** A pure core function takes a timeline and verdict and returns actions; the worker only carries them out. Related events in one transaction. Property tests: every unfinished job is claimable, leased, parked, paused or awaiting review. Behaviour unchanged.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `settle`, `reap`, `execute_and_settle` in bin/worker/mod.rs; `next_claim`, `fold_stages`, `pipeline_done` in core/stage.rs; `apply` in core/job.rs; `append_in` in bin/sqlite_store.rs.

**Not in this ticket:** Claim tokens: `claim-tokens`. Shipping as its own step: `resumable-shipping`. New states: `steer-jobs`, `review-first`.

**Read more:** spec.md "No stuck jobs", "Testing Decisions".

## Acceptance criteria

- [ ] Behaviour is unchanged for existing scenarios
- [ ] Property tests show that every unfinished job is claimable, leased, parked, paused or awaiting review
- [ ] Related events are written in one transaction
