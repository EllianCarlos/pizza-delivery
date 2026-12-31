---
id: steer-jobs
title: Steer a job while it runs
blocked_by: [resumable-shipping, pause-everything]
phase: Owner control
status: ready-for-agent
---

**What to build:** Pause, resume, retry from a stage, ship again and amend, on every surface.

## Context

**Why:** After submit the only control is cancel. A job failing on a missing credential cannot be shipped again; a new job repeats every stage. needs-human is a dead end, and replies drop the parent's options.

**Decided:** Pause, resume, retry from a stage, ship again, amend (model, limits, remaining stages); each a ledger event with actor; same requests on web, TUI and CLI; confirm destructive actions; stopped jobs resume in place; follow-ups inherit options including report-only.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `Request` in core/api.rs; `cancel`, `reply` (`options: None`) in bin/handler.rs; `route` in bin/http.rs; `next_state` in core/job.rs; `cancellable` in web/src/panels.tsx; bin/tui/mod.rs.

**Not in this ticket:** Global pause: `pause-everything`. Ship resumption: `resumable-shipping`. Waiting for review: `review-first`. Undo: `undo-a-job`. Acceptance: `ui-acceptance`.

**Read more:** spec.md "Owner control".

## Acceptance criteria

- [ ] Each action is a ledger event with an actor
- [ ] A stopped job resumes in place
- [ ] A follow-up job keeps its parent options
