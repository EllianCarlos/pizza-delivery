---
id: merge-check
title: Merge check with a replaceable classifier
blocked_by: [readable-reviews, merge-exact-commit, diff-facts]
phase: Safe merging
status: ready-for-agent
---

**What to build:** A small model answers merge or hold through an interface the owner can later back with a classifier.

## Context

**Why:** A reviewer wrote that the branch should not be merged, tagged it non-blocking, and the daemon merged it.

**Decided:** Very small model behind an interface; owner builds the classifier later. Input: request, diff summary, findings, verify result, choices; not the author's claims. Holds only with a listed reason (not what was asked, reviewer advised against, deletes data or hard to undo, exposes secret, unrequested sensitive files) and a quote. No usable answer after one retry merges (owner: "yes for now"). Record reason, model, cost. Until `fix-with-new-agent` lands, a hold leaves a draft.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `merge_outcome`, `review_passed`, `ship` in bin/worker/ship.rs; `DiffPolicy`, `is_sensitive` in core/ship.rs; `ask_decider` in bin/worker/shadow.rs (existing small-model call). No merge-check interface located.

**Not in this ticket:** Fixed checks on the commit: `merge-exact-commit`. Verdict: `readable-reviews`. Wrong-answer recording on revert: `undo-a-job`.

**Read more:** spec.md "Auto-merge".

## Acceptance criteria

- [ ] A hold without a listed reason and a quote counts as merge
- [ ] A hold leaves a draft PR with its reason and does not ask the owner; `fix-with-new-agent` later sends it to a new agent
- [ ] No usable answer after one retry merges and is recorded
- [ ] Recorded cases hold the website PR and pass the good merges
- [ ] Sensitive files alone do not hold a change the owner asked for
