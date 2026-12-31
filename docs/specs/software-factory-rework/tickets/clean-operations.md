---
id: clean-operations
title: Install, deploy and cleanup that work
blocked_by: [interruptions-are-not-failures, storage-location]
phase: No stuck jobs
status: ready-for-agent
---

**What to build:** The documented steps work, and finished worktrees are removed.

## Context

**Why:** `deploy.sh` needs `pizza-delivery-daemon.service`, but `install-service` and the Nix module write `pizza-delivery.service`; no service is installed. Deploy restarts without checking running jobs. Cleanup never removes anything: untracked `.opencode/` makes worktrees look dirty.

**Decided:** One unit name everywhere and check it before building; deploy waits for or safely stops running stages; ignore harness state when judging dirtiness; keep unpushed work. Keep the careful worktree deletion. The build loop must not start the live daemon.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): scripts/deploy.sh (`unit` default, restart step); `install_service`, `service_unit` in bin/main.rs; `is_dirty`, `HARNESS_STATE` in bin/git.rs; `worktree_removable` in core/resilience.rs; `sweep` in bin/worker/mod.rs; nix/ module.

**Not in this ticket:** SIGTERM handling and retry counting: `interruptions-are-not-failures`. Data locations: `storage-location`. Health checks: `doctor`.

**Read more:** spec.md "No stuck jobs", "Further Notes".

## Acceptance criteria

- [ ] Install and deploy use the same service name
- [ ] Deploy waits for or safely stops running stages
- [ ] Finished worktrees are removed even with agent state files, and unpushed work is kept
