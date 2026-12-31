---
id: readable-reviews
title: Reviews that cannot be misread
blocked_by: []
phase: Safe merging
status: merged
---

**What to build:** Review gives a structured approve or reject with evidence.

## Context

**Why:** A real blocking review was lost to bullet format and later overwritten; 23.7M tokens were lost. The parser ignores lines not starting `- ` or `* `, so numbered findings pass; a stale review.md can be reread.

**Decided:** Structured verdict: decision, findings with evidence, a result per acceptance criterion; also answer whether it does what was asked, apart from code quality. Format error: format-only repair, then one new review; keep the first report; unreadable never approves. Read-only reviewer. Criterion ids and their validation belong to `checked-criteria`.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `parse_report`, `blocking`, `decide` in core/review.rs; `accept_output`, `accept_review` in bin/worker/accept.rs; `review_passed` in bin/worker/ship.rs; core/prompts/review.md.

**Not in this ticket:** Commit pinning: `merge-exact-commit`. Holding merges: `merge-check`. Different model: `mixed-reviewers`.

**Read more:** spec.md "Proof".

## Acceptance criteria

- [ ] Numbered, unbulleted, prose and empty findings never count as approval
- [ ] A format error triggers a format-only repair, then one new review
- [ ] The first report is kept
- [ ] "Should not be merged" cannot be recorded as approval
- [ ] Review answers "does this do what was asked?" separately from "is the code good?"
