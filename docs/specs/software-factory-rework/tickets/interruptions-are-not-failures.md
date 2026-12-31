---
id: interruptions-are-not-failures
title: Restarts are not agent failures
blocked_by: [claim-tokens]
phase: No stuck jobs
status: ready-for-agent
---

**What to build:** Restarts and suspends resume the same agent, and shutdown is clean.

## Context

**Why:** No SIGTERM or SIGINT handler exists; the 30 s grace applies only to the `stop` request. A deploy mid-job kills the agent and counts as a crash, so two deploys can fail healthy work.

**Decided:** Interruption is its own retry cause and does not use agent retries. Restarts and suspends resume the same agent. On a stop signal, stop claiming, let stages finish or commit work in progress. Agent state files are never committed. Keep the retry caps.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `interrupt`, `retry_cause` in bin/worker/mod.rs; `commit_wip`, `HARNESS_STATE` in bin/git.rs; `serve`, `stop_running_stage` in bin/server.rs; crates/pizza-delivery/tests/resilience.rs.

**Not in this ticket:** Claim tokens: `claim-tokens` (done first). Deploy script and worktree cleanup: `clean-operations`. Shipping recovery: `resumable-shipping`.

**Read more:** spec.md "No stuck jobs".

## Acceptance criteria

- [ ] Three restarts do not use up retries
- [ ] A stop signal lets stages finish or saves their work
- [ ] Agent state files are never committed
