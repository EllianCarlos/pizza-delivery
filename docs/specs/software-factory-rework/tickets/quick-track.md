---
id: quick-track
title: Do quick things quickly
blocked_by: [already-done, verify-command, workflow-definitions]
phase: Less waste
status: ready-for-agent
---

**What to build:** Small changes and questions skip the full pipeline.

## Context

**Why:** A report-only job and a question ran the full pipeline; the question became a feature because `classify` defaults to full feature. Small changes pay the same ceremony.

**Decided:** Triage chooses answer only, quick change, bug fix, full feature or investigate; quick change is one agent, verify and merge check, no spec (and no review); match whole words; report low confidence as low; job worktrees are never candidate repositories. Owner wants quick things to stay possible. A quick change skips review only when its verify command passed.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `classify`, `has_any`, `plan_for`, `score`, `rank` in core/triage.rs; `SystemIndex`, `engram_directories` in bin/triage.rs; crates/pizza-delivery/tests/triage.rs.

**Not in this ticket:** "Already done": `already-done`. Workflow format: `workflow-definitions`. Running the check: `verify-command`.

**Read more:** spec.md "Less waste", "The loop, step by step".

## Acceptance criteria

- [ ] A question gets an answer and no PR
- [ ] A quick change runs one agent, the check and the merge check
- [ ] The 33 past prompts are sorted correctly, with private text removed
- [ ] Another job's worktree is never chosen as the repository
- [ ] A quick change merges without a review only when the verify command passed; with no verify command it gets a review
- [ ] Requests are matched on whole words, and low confidence is reported as low
