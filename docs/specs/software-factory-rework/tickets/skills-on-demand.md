---
id: skills-on-demand
title: Extra skills for long jobs
blocked_by: [lean-sessions]
phase: Less waste
status: ready-for-agent
---

**What to build:** A job can load skills such as ketchup only when needed.

## Context

**Why:** The owner wants extra skills for long-running sessions, without every run paying for them.

**Decided:** A job can request skills such as `ketchup`, `show-me-your-work` and `handoff`; loaded only when used. Not adopted: `poteto-mode` router, `swarm`, `arena`, `wayfinder`, `budget-negotiator`. Owner: might want on-demand skills like ketchup (plannotator-result-2, comment 26).

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `stage_capabilities` in core/routing.rs; `render_prompt` in bin/worker/prompt.rs. No on-demand loading code located.

**Not in this ticket:** Trimming the default load: `lean-sessions` (first). Per-step skill declarations: `workflow-definitions`.

**Read more:** spec.md "The loop, step by step".

## Acceptance criteria

- [ ] An unused skill adds no tokens
- [ ] A long job can produce a catch-up summary
