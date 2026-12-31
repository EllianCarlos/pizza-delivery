---
id: codex-agent
title: Add codex as an agent
blocked_by: [agent-definitions]
phase: Proof
status: ready-for-agent
---

**What to build:** codex can run any stage, beside agy, opencode and Claude.

## Context

**Why:** The same model wrote and reviewed in about 70% of reviewed jobs; the owner wants mixed vendors.

**Decided:** agy, codex and Claude can each implement, review or check; a codex adapter is added. Owner: mixing across roles makes sense (plannotator-result-2, comment 4). Use the CLI, not provider APIs. Same contract test as other agents, from real output.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `AdapterKind` in core/routing.rs; `argv` in bin/agent.rs; `classify` in core/classify.rs; `list_models` in bin/routing_check.rs. After `agent-definitions` these should be one module. No codex code located.

**Not in this ticket:** Definition structure: `agent-definitions`. Choosing a different reviewer: `mixed-reviewers`. Full usage fields for all agents: `real-usage`.

**Read more:** spec.md "Proof", "Architecture".

## Acceptance criteria

- [ ] A fixture from real codex output drives its parser
- [ ] Usage, errors and session id are recorded
- [ ] Routing check lists its models or says it cannot
