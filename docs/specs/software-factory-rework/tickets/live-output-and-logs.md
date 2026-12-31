---
id: live-output-and-logs
title: Live output and durable logs
blocked_by: [storage-location]
phase: Observability
status: ready-for-agent
---

**What to build:** The owner follows an agent live and can read logs later.

## Context

**Why:** Raw output is written only after the agent exits; tool calls appear just before `agent-finished`, up to 7 minutes late. A client-started daemon sends stdout and stderr to null.

**Decided:** Raw output written as it arrives; live stream carries output and running usage; structured logs with job, stage, attempt and agent session ids to a rotated file and the journal. OpenTelemetry is optional and later.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `spawn_daemon` in bin/client.rs; raw-output write in bin/worker/stage.rs (`std::fs::write` of `raw-output`); `useLiveEvents`, `KINDS` in web/src/hooks.ts; event stream in bin/http.rs.

**Not in this ticket:** Why a model ran, saved prompts: `explain-decisions`. Stopping at a limit: `live-limits`. Log location: `storage-location`.

**Read more:** spec.md "Observability".

## Acceptance criteria

- [ ] Output appears as it is produced
- [ ] Logs carry job, stage, attempt and session ids, and are rotated
- [ ] Logs exist however the daemon was started
- [ ] Each running stage shows agent, model, elapsed time and spend
