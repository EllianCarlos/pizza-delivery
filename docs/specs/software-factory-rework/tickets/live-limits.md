---
id: live-limits
title: Stop a run at its limit
blocked_by: [real-usage, pure-settlement]
phase: Token truth
status: ready-for-agent
---

**What to build:** Limits apply while an agent runs.

## Context

**Why:** For Claude the cap is checked only after a stage ends; agy and opencode usage counts as zero, so it never fires. One job used 23.7M tokens while the ledger saw 0.4M.

**Decided:** Stream output; pass remaining budget to Claude; the daemon stops other agents over limit; keep finished work; warn first and allow extension. Starting limits: $5 per job, $10 per day, 1M uncached tokens per job where no cost is reported. Unknown usage is never zero.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `actual_overrun` in core/budget.rs; `record_budget` in bin/worker/record.rs; calls in `settle` (bin/worker/mod.rs) and bin/worker/stage.rs; `--max-budget-usd` in bin/agent.rs; budget settings in bin/config.rs.

**Not in this ticket:** Parsing usage: `real-usage`. Reports: `cost-metrics`. Disk limits: `storage-location`.

**Read more:** spec.md "Token truth".

## Acceptance criteria

- [ ] A run over its limit is stopped before it exits, and its work is kept
- [ ] Limits exist per stage, job and day
- [ ] The owner is warned first and can extend
