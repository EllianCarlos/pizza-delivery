---
id: cost-metrics
title: Show what changes cost
blocked_by: [real-usage]
phase: Token truth
status: ready-for-agent
---

**What to build:** Cost over time by repository, stage and model, and per merged change.

## Context

**Why:** Insights totals only by stage and agent; nothing gives spend over time or per merged change. The web sums known costs only yet labels it "Total cost". About half of tokens went to jobs that delivered nothing.

**Decided:** Measures: useful-job rate, rescue rate, tokens and cost per merged change, fix rounds, review reject rate; by repository, stage and model. Starting limits ($5 per job, $10 per day, 1M uncached tokens) are reviewed once metrics exist. Owner: collect metrics before deciding. Fix rounds and review reject rate belong to `outcome-reports`.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `aggregate`, `render_insights` in core/insights.rs; bin/insights_cmd.rs; `actual_cost_microusd` in core/budget.rs; web/src/insights.ts, InsightsPanel.tsx, `jobSummary` (web).

**Not in this ticket:** Recording usage: `real-usage`. Enforcing limits: `live-limits`. Per prompt version and evals: `outcome-reports`.

**Read more:** spec.md "Observability", "Token truth".

## Acceptance criteria

- [ ] Web UI and CLI show the same totals
- [ ] Rescue rate and useful-job rate are shown
- [ ] There is enough data to review the starting limits
- [ ] Estimates come from real history, ignore unknown values and show their error
