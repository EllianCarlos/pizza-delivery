---
id: intent-and-choices
title: Record intent and choices
blocked_by: [pure-settlement]
phase: Audit
status: ready-for-agent
---

**What to build:** Each job says what it understood and what it chose.

## Context

**Why:** The factory did the smallest or opposite reading of requests; confidence scores almost never signal doubt (2 of 434 items). Inbox dismissals outnumber real replies.

**Decided:** Record intent: goal, sign of success, how the owner profile shaped it. Each unclear point: options, pick, reason, how to change. Large choices get one opposing round from a second model. Owner: best is not asking; be transparent; agents settle doubts among themselves; fulfil the goal, not the minimum.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): core/prompts/disambiguate.md; `accept_disambiguate` in bin/worker/accept.rs; `validate` in core/disambiguate.rs; `parse_feedback`, `inherited_assumptions` in core/feedback.rs; `restate` in core/triage.rs.

**Not in this ticket:** Waiting for owner on request: `review-first`. Card display: `audit-card`. Profile contents: `owner-profile`.

**Read more:** spec.md "Audit", "Solution".

## Acceptance criteria

- [ ] The intent has a goal and a sign of success
- [ ] Each choice has options, pick, reason and how to change it
- [ ] A large choice gets one opposing round from another model
- [ ] No stage asks the owner
