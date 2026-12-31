---
id: undo-a-job
title: Undo a merged job
blocked_by: [audit-card, resumable-shipping]
phase: Audit
status: ready-for-agent
---

**What to build:** One action reverts a merge, and another also tries again with a comment.

## Context

**Why:** A wrongly merged website PR needed another PR to remove its files; there is no undo action.

**Decided:** Undo opens and merges a revert through the same checks; work built on it is reported, not forced; a second action also retries with the owner's comment; a revert is recorded as a wrong merge-check answer. Every action records how to reverse it; something with no undo is skipped and shown in the audit. Owner: work should never be irreversible.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `Request` in core/api.rs; `deliver`, `merge_outcome` in bin/worker/ship.rs; `merge_pr` in bin/git.rs; `PrMerged` in core/event.rs. No revert code located.

**Not in this ticket:** Audit card and marks: `audit-card`. Resumable ship: `resumable-shipping`. The merge check itself: `merge-check`.

**Read more:** spec.md "Audit", "My readings of your comments, to audit".

## Acceptance criteria

- [ ] A revert goes through the same checks and merges
- [ ] Later work that depends on it is reported, not forced
- [ ] The merge check records a wrong answer
