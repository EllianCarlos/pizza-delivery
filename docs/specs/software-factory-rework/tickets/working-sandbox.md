---
id: working-sandbox
title: A sandbox that works, with an opt-out
blocked_by: [live-output-and-logs, one-config]
phase: Sandbox
status: ready-for-agent
---

**What to build:** Agents run confined by default, and one job can opt out.

## Context

**Why:** Agents run unsandboxed with the daemon environment, while audit events list mounts never applied. bubblewrap cannot start: `/dev` is mounted before `/`; linked-worktree commits also need the main repository's git data.

**Decided:** On by default once it works; per-job "no sandboxing" box on every submit form and CLI (owner, plannotator-result-2 comment 11); minimal environment; MCP secrets unreadable; audit records what was applied. No tool the pipeline needs may be blocked.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `wrap` implementations, `SandboxKind`, `profile_for`, `TrustConfig` in core/sandbox.rs; writable list in bin/worker/stage.rs (adds HOME for `act`); `audit` in bin/worker/record.rs; `argv` and env setup in bin/agent.rs; bin/sandbox.rs.

**Not in this ticket:** Prompt marking and redaction: `untrusted-text`. Host allowlist: `known-hosts`.

**Read more:** spec.md "Sandbox".

## Acceptance criteria

- [ ] git commits, builds and each agent work inside it
- [ ] Every submit form and the CLI offer "no sandboxing"
- [ ] The audit card and ledger show what was really applied
- [ ] Agents do not receive the daemon environment or MCP secrets
