---
id: factory-end-to-end-test
title: One end-to-end test of the whole factory
blocked_by: []
phase: Ground rules
status: merged
---

**What to build:** A test submits a job through the real binary and follows it to a merged PR, with fake agents, a bare git remote and a fake gh.

## Context

**Why:** No test drives the real binary to `pr-merged`; merging is tested only with a fake Git. The daemon can strand or mis-merge jobs that unit tests miss.

**Decided:** Main test seam: real binary, fake agents, bare git remote, fake `gh`, temporary directories; submit through the API and assert ledger, git remote and PR calls. New end-to-end behaviour is tested here first. Never touch the live data dir or daemon.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): crates/pizza-delivery/tests/harness/mod.rs; tests/pipeline.rs, tests/walking_skeleton.rs; bin/worker/tests/merge.rs; `merge_readiness`, `merge_pr` in bin/git.rs; `deliver` in bin/worker/ship.rs.

**Not in this ticket:** Behaviour fixes themselves belong to their tickets (`already-done`, `merge-exact-commit`, `resumable-shipping`). Instructions document: `agent-instructions`.

**Read more:** spec.md "Testing Decisions".

## Acceptance criteria

- [ ] It asserts the ordered ledger events from submit to merge
- [ ] It runs in CI without network access
- [ ] Later tickets can add a scenario in a few lines
