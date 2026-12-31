---
id: resumable-shipping
title: Shipping survives a crash
blocked_by: [pure-settlement, merge-exact-commit]
phase: No stuck jobs
status: ready-for-agent
---

**What to build:** Shipping is its own claimable step.

## Context

**Why:** `settle` appends `stage-succeeded` then calls `deliver`, its only caller; a restart in the CI wait strands the job with a finished branch and maybe an open PR.

**Decided:** Shipping is a claimable, resumable step with its own ledgered progress (for example `ship-started`, `ship-finished`), every part safe to repeat: reuse the PR, detect already merged. A startup pass requeues running stages without a lease. Required test: crash at every step. No force-push.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `settle`, `reap` in bin/worker/mod.rs; `deliver`, `ship`, `merge_outcome`, `parent_merged` in bin/worker/ship.rs; `open_draft_pr`, `existing_pr_url`, `push` in bin/git.rs; `next_claim` in core/stage.rs.

**Not in this ticket:** Pure action list: `pure-settlement`. Commit pin and cancel: `merge-exact-commit`. Ship again by hand: `steer-jobs`.

**Read more:** spec.md "No stuck jobs".

## Acceptance criteria

- [ ] Killing the daemon at each step of settling and shipping ends in a correct final state with one PR
- [ ] Waiting for CI does not hold a worker slot
- [ ] A running stage without a lease is recovered at startup
