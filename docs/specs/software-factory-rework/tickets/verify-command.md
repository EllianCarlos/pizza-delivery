---
id: verify-command
title: The daemon runs the verify command
blocked_by: [pure-settlement]
phase: Proof
status: ready-for-agent
---

**What to build:** Implement and fix pass only when the daemon has run the check itself.

## Context

**Why:** The daemon never runs tests; implement succeeds on a well-formed handoff.

**Decided:** Run it after implement and fix; a `verification-recorded` event stores command, commit, exit code, duration, output artifact; compare failures with the base commit; find from CI or project files, overridable. No command and no CI: code stays draft, text may merge. Owner approved (plannotator-result-2, comments 5 and 6).

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `accept_output` in bin/worker/accept.rs (validates only disambiguate, spec, review); `execute` in bin/worker/stage.rs; `ReadyWithoutChecks` in bin/git.rs; `local_model_wrote_code` in bin/worker/ship.rs. No verify runner located.

**Not in this ticket:** Fix loop: `fix-with-new-agent`. Profile file: `one-config`. Commit pin: `merge-exact-commit`.

**Read more:** spec.md "Proof", "Auto-merge".

## Acceptance criteria

- [ ] A failing suite cannot reach review
- [ ] Command, commit, exit code and output are recorded
- [ ] A failure is compared with the base commit
- [ ] The command is found from CI or project files and can be overridden
- [ ] Code with no verify command and no CI stays a draft; text changes can merge
