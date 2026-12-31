---
id: fix-with-new-agent
title: A new agent fixes what the verifier rejected
blocked_by: [readable-reviews, verify-command, mixed-reviewers]
phase: Proof
status: ready-for-agent
---

**What to build:** Failures and findings go to a fresh agent, and the daemon changes approach before giving up.

## Context

**Why:** The fix stage has never run: no fix stages in 33 jobs and no blocking findings in 16 reviews. Nothing checks progress between rounds.

**Decided:** Author submits, verifier decides; on failure a new agent takes over (owner, plannotator-result-2 comment 19). First repeat changes the model, second the approach, third ends with the best version as a draft. Only the daemon ends a job; agents hand over work done, left and why. Owner: agents must not stop to ask a human.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `decide`, `MAX_FIX_ROUNDS` in core/review.rs; `plan_review_follow_up` in bin/worker/accept.rs; `red_ci` in bin/worker/ship.rs; `amend_plan` in core/triage.rs; core/prompts/fix.md (speaks only of `[blocking]`, not CI failures).

**Not in this ticket:** Verdict format: `readable-reviews`. Running checks: `verify-command`. Reviewer choice: `mixed-reviewers`.

**Read more:** spec.md "Proof", "No stuck jobs", "The loop, step by step".

## Acceptance criteria

- [ ] A blocking finding starts a fix with that finding as target
- [ ] The first repeat changes the model, the second the approach, and the third ends as a draft
- [ ] No agent can end a job by asking for a human
- [ ] A merge check hold starts a fix with its reason as target
- [ ] An agent that stops leaves a handover with work done, work left and reason, and the next agent receives it
