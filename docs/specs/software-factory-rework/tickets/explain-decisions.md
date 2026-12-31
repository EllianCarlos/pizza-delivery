---
id: explain-decisions
title: Explain models and failures
blocked_by: [pure-settlement]
phase: Observability
status: ready-for-agent
---

**What to build:** The owner sees why a model ran and why a job stopped.

## Context

**Why:** `agent-invoked` records no model and skipped candidates are never written. A wrong model name (404) was followed by "every candidate is out of quota". Only the prompt hash is stored, so the prompt cannot be read back. Failure reasons are raw, one over 8,000 bytes.

**Decided:** `agent-invoked` records model, reason and skipped candidates; the rendered prompt is saved as an artifact. UAT: failures say what happened, whether work was kept and what comes next; "why this model" is answered on the page.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `route`, `Skip`, `Routed`, `resolve_models` in core/routing.rs; `execute`, `fall_back`, `record_quota` in bin/worker/stage.rs; `render_prompt` in bin/worker/prompt.rs; `EventPayload` in core/event.rs.

**Not in this ticket:** Live output and log files: `live-output-and-logs`. Cost reports: `cost-metrics`.

**Read more:** spec.md "Observability".

## Acceptance criteria

- [ ] Chosen and skipped models are recorded with reasons
- [ ] The exact prompt is saved for each attempt
- [ ] A wrong model name shows the provider error, not "out of quota"
