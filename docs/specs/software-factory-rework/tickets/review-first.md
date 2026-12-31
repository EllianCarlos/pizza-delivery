---
id: review-first
title: Wait for the owner when the request asks for a review
blocked_by: [intent-and-choices, steer-jobs]
phase: Audit
status: ready-for-agent
---

**What to build:** A request such as "plan this and let me review it" stops at the plan. The owner comments or approves on any surface. All other jobs keep the audit-after default.

## Context

**Why:** No approval state or request exists, so a request to see the plan first cannot be honoured.

**Decided:** Only when the request or a submit-form box asks; new state `awaiting-review` holds no lease; comments make a new version and another review; silence is never approval. Owner rejected checking by default and rejected an absolute "never ask". The notes' timeout-then-proceed and question-round proposals conflict with this and are not the decision.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `Request` in core/api.rs; `JobState`/`next_state` in core/job.rs; `next_claim` in core/stage.rs; `TriageOptions` in core/triage.rs; web/src/options.ts `buildOptions`.

**Not in this ticket:** Choices agents make alone: `intent-and-choices`. General pause, resume and amend: `steer-jobs`.

**Read more:** spec.md "Owner control", "My readings of your comments, to audit".

## Acceptance criteria

- [ ] A request that asks for a review first waits, and holds no agent
- [ ] The submit forms and CLI offer the same choice
- [ ] Comments produce a new version and another review
- [ ] No later stage starts without approval, however long the wait
- [ ] A request that does not ask for a review never waits
