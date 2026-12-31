---
id: checked-criteria
title: Every criterion has a check and a result
blocked_by: [readable-reviews, factory-end-to-end-test]
phase: Proof
status: ready-for-agent
---

**What to build:** A spec names how each criterion is checked, and the review answers each one.

## Context

**Why:** a review can pass without saying which criteria were proven.

**Decided:** the verdict format comes from `readable-reviews`; this ticket connects it to the spec.

**Starting points** (as of 1302039): `accept_spec` and `accept_review` in the worker's `accept.rs`; the spec validation in the core `spec.rs`.

**Read more:** spec.md "Proof".

## Acceptance criteria

- [ ] The daemon rejects a spec whose criteria lack an id or a check
- [ ] The review gives a result for each criterion, and a missing result counts as not proven
- [ ] Older specs still load
- [ ] A verdict that is not valid text, is a link, is oversized or has invisible-only reasons is unreadable, and never stalls the stage
- [ ] An unreadable rejection from a timed-out attempt cannot be overruled by one later approval
