---
id: agent-definitions
title: Add an agent by filling in one definition
blocked_by: []
phase: Ground rules
status: merged
---

**What to build:** Each agent is one complete definition behind a port. Claude, opencode, agy and Hermes move to it with no change in behaviour.

## Context

**Why:** Agent behaviour is spread over at least twelve places in four files, so adding an agent is error-prone.

**Decided:** Ports and adapters; one complete module per agent: command, parsing, errors and quota, capabilities, models, triage hints, suitable stages, limits, sandbox needs. Compiled in; run-time plugins are out of scope. Owner: onboarding an agent should fill in everything, including when triage picks it.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `AdapterKind` and `capabilities` in core/routing.rs; `classify` in core/classify.rs; `of_type`, `usage_of` in core/claude.rs; `argv` in bin/agent.rs; `adapter_name`, `list_models` in bin/routing_check.rs; `AdapterKind` uses also in bin/server.rs.

**Not in this ticket:** Workflow modules: `workflow-definitions`. codex: `codex-agent`. Usage accuracy: `real-usage`. Behaviour must not change here.

**Read more:** spec.md "Architecture" and "Testing Decisions".

## Acceptance criteria

- [ ] Command, parsing, errors, quota, capabilities, models, triage hints, suitable stages, limits and sandbox needs live in one module per agent
- [ ] A missing part fails to compile or fails at startup with a clear message
- [ ] No code outside the definitions matches on the agent kind
- [ ] One contract test runs against every agent with recorded output
- [ ] A short guide lists the steps to add an agent
