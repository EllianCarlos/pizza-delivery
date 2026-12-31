---
id: real-usage
title: Record real usage for every agent
blocked_by: [agent-definitions]
phase: Token truth
status: verifying
---

**What to build:** Spend is right for agy, opencode, codex and Claude.

## Context

**Why:** Ledger shows 17.6M tokens against at least 88.7M raw. Claude multi-result runs record zero (14 of 45); agy and opencode usage is discarded.

**Decided:** Separate fresh input, cache write, cache read, output, reasoning and cost, with a mark: reported, estimated or unknown. Backfill from saved raw output as new events. Estimates ignore unknown values and show their error. Claude: sum `modelUsage`, falling back to all results. Estimates ignoring unknowns and showing error are in no ticket's criteria.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `of_type`, `usage_of` in core/claude.rs; `classify` in core/classify.rs (returns `Usage::default()` for non-Claude); `Usage` in core/usage.rs; `actual_total`, `samples`, `estimate_stage` in core/budget.rs; bin/worker/memorize.rs `memorize`.

**Not in this ticket:** Enforcing limits: `live-limits`. Reports: `cost-metrics`. codex parser: `codex-agent`.

**Read more:** spec.md "Token truth".

## Acceptance criteria

- [ ] Replaying saved output matches agent-reported totals within 1%
- [ ] Unknown is shown as unknown, never zero
- [ ] Memorize and triage runs are counted
- [ ] Old jobs are backfilled with new events
