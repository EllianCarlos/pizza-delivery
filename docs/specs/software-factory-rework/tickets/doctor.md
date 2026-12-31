---
id: doctor
title: One command that checks everything
blocked_by: [ledger-safety, storage-location]
phase: Observability
status: ready-for-agent
---

**What to build:** Doctor checks agents, models, credentials, service, config, disk and ledger.

## Context

**Why:** There is no health command. Past failures it could catch early: missing push credentials, unknown model names, a repository without `main`, a wrong repository path.

**Decided:** One command checks agents, models, credentials, service, config, disk and ledger; each problem has a fix; it changes nothing. Notes suggest: agent binaries, `gh` auth and push access per repo, sandbox, worker threads, non-zero exit.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): Not located: no doctor subcommand in bin/main.rs. Related: `run` in bin/routing_check.rs, `model_warnings`; `command_available`, `check_repo` in bin/server.rs; `load_trust` in bin/sandbox.rs.

**Not in this ticket:** Per-job checks before spending: `preflight`. Ledger check and rebuild: `ledger-safety`. Disk warnings in the daemon: `storage-location`.

**Read more:** spec.md "Observability".

## Acceptance criteria

- [ ] Each problem comes with a fix
- [ ] It changes nothing
