---
id: already-done
title: End a job that is already done, and never ship a lone spec
blocked_by: [factory-end-to-end-test]
phase: Safe merging
status: ready-for-agent
---

**What to build:** The website request ends as "already done" with evidence and no PR.

## Context

**Why:** A request to remove spec files from a website PR auto-merged a PR holding only three new spec files; it was already done, the pipeline could not say so, and the reviewer's advice not to merge was tagged non-blocking.

**Decided:** The first stage can end a job as "already done" with evidence and no later stages. A spec ships only with the code it describes. "This project does not use this pattern" becomes a saved repository preference. Owner rejected blaming specs as such and wants specs kept in repositories for later harness work (plannotator-result-2, comment 10).

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `ship` in bin/worker/ship.rs (only `files.is_empty()` counts as no change); `plan_for`, `classify` in core/triage.rs; `spec_dir` in bin/worker/mod.rs; core/prompts/spec.md (requires a spec even when nothing needs building).

**Not in this ticket:** Structured review verdict: `readable-reviews`. Merge check comparing change to request: `merge-check`. Question and quick paths: `quick-track`.

**Read more:** spec.md "Auto-merge" ("What really happened on the website").

## Acceptance criteria

- [ ] A replay of the website job ends with no spec stage, PR or merge
- [ ] A PR holding only a spec is not merged
- [ ] A spec still ships beside the code it describes
- [ ] A repository can be set to receive no specs
