---
id: merge-exact-commit
title: Merge only the reviewed commit
blocked_by: [factory-end-to-end-test, cancel-stops-work]
phase: Safe merging
status: ready-for-agent
---

**What to build:** What merges is exactly what was reviewed and verified.

## Context

**Why:** No commit sha is stored with a review; `ship` commits dirty files with `--no-verify`; `gh pr merge` has no head pin after up to 20 minutes of waiting; cancel during the CI wait does not stop the merge.

**Decided:** Merged commit equals the reviewed and verified commit. Cancel and pause are checked again just before each external effect. Skipped checks do not count as passing. Required test: cancel during CI wait.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `deliver`, `merge_outcome`, `ship` in bin/worker/ship.rs; `merge_readiness`, `merge_pr`, `commit_wip` in bin/git.rs; `cancelled` in bin/worker/mod.rs; `cancel` in bin/handler.rs.

**Not in this ticket:** Verdict format: `readable-reviews`. Pause state: `pause-everything`. Resumable shipping: `resumable-shipping`. Model judgement: `merge-check`.

**Read more:** spec.md "Auto-merge" (step one), "Other safety".

## Acceptance criteria

- [ ] A draft PR never counts as mergeable
- [ ] A change after review leads to another review, not a merge
- [ ] Skipped checks do not count as passing
