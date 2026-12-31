---
id: outcome-reports
title: Learn from outcomes
blocked_by: [cost-metrics, audit-card]
phase: Learning
status: ready-for-agent
---

**What to build:** Reports compare models and prompt versions, and evals test prompts on fixed tasks.

## Context

**Why:** Routing never learns: a local model stayed first through 10 runs with no success. Prompt edits ship with no quality signal.

**Decided:** Success, rescue, tokens and cost by stage, model and prompt version; routing changes suggested, never automatic (out of scope). Evals: small fixed tasks with known defects, on demand, recording pass rate and cost. Specs, reviews and audits are kept as test data.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `aggregate`, `proposals`, `render_insights` in core/insights.rs; bin/insights_cmd.rs; `sha256_hex`, `Template` in core/prompt.rs. No eval runner located.

**Not in this ticket:** Cost over time: `cost-metrics`. Good/wrong marks: `audit-card`. Profile rules: `owner-profile`.

**Read more:** spec.md "Learning".

## Acceptance criteria

- [ ] Success, rescue, tokens and cost are shown by stage, model and prompt version
- [ ] An eval run reports pass rate and cost
- [ ] Routing changes are suggested, not applied
- [ ] Fix rounds and review rejection rate are shown
