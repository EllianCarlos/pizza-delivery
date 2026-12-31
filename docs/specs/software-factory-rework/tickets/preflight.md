---
id: preflight
title: Check git and access before spending tokens
blocked_by: [factory-end-to-end-test]
phase: Less waste
status: ready-for-agent
---

**What to build:** Problems with repository, remote, branch or push access stop a job before any agent runs.

## Context

**Why:** Six jobs failed at ship after 14.0M tokens; nine of ten failed jobs died in git, worktree or ship steps. No push or credential check happens before the first stage.

**Decided:** Check repository, base branch, remote, push access and worktree before the first agent. The message names the fix. Shipping can be retried without earlier stages. Some past errors are already fixed (`--head`, empty branch); do not redo them.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `check_repo` in bin/server.rs; `ensure_worktree`, `default_branch`, `push` in bin/git.rs; `work_branch`, `worktree_of` in bin/worker/mod.rs; bin/triage.rs `tick`.

**Not in this ticket:** Full health command: `doctor`. Ship-again control: `steer-jobs`. Resumable ship step: `resumable-shipping`.

**Read more:** spec.md "Less waste".

## Acceptance criteria

- [ ] The past worktree and push failures are caught with no agent run
- [ ] The message names the fix
- [ ] Shipping can be retried without earlier stages
