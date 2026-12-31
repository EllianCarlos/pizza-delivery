---
id: workflow-definitions
title: Add a workflow by filling in one definition
blocked_by: [pure-settlement, agent-definitions]
phase: No stuck jobs
status: ready-for-agent
---

**What to build:** Each workflow is one definition: when triage chooses it, its steps, and each step's prompt, skills, tools, evidence and next step.

## Context

**Why:** Stage rules are spread over five files; no prompt names the skills the design says drive stages.

**Decided:** One module per workflow: when triage picks it, ordered steps, each step's prompt, skills, tools, evidence and next step; compiled in; missing parts fail at startup. Skills become short pinned excerpts or Rust checks. The spec's loop diagram and step table are the target; a test checks the documented diagram. Owner prefers diagrams.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `Template`, `plan_for`, `current_plan` in core/triage.rs; `next_claim`, `pipeline` in core/stage.rs; `stage_capabilities` in core/routing.rs; `render_prompt` in bin/worker/prompt.rs; `accept_output` in bin/worker/accept.rs; `tier_of` in bin/worker/mod.rs.

**Not in this ticket:** Agent modules: `agent-definitions`. Quick workflow behaviour: `quick-track`. No behaviour change here.

**Read more:** spec.md "Architecture", "The loop, step by step".

## Acceptance criteria

- [ ] The current pipeline runs from a definition with no change in behaviour
- [ ] A test-only workflow can be added without editing the worker
- [ ] An incomplete definition fails at startup with a clear message
- [ ] The loop diagram in the docs matches the definition, checked by a test
