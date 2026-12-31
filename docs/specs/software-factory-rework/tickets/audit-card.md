---
id: audit-card
title: Audit card for every finished job
blocked_by: [intent-and-choices, verify-command]
phase: Audit
status: ready-for-agent
---

**What to build:** The owner checks a job in a minute, on any surface.

## Context

**Why:** The owner cannot rate a result or PR, and the write actions are few, so finished work is not checked in a structured way.

**Decided:** Card: intent, result, choices, evidence, cost, undo; readable in a minute, details one step away. Mark good or wrong with optional comment; "Wrong" can undo, retry or both. Owner: do not verify before by default, make it auditable and audit after; audit from the phone. UAT: intent, result, cost and undo fit the first phone screen.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `Request` in core/api.rs; `DetailPanel` in web/src/panels.tsx; bin/tui/ui.rs; `render_pr_body` in core/ship.rs; `classify` in core/notify.rs. No audit or rating code exists (none located).

**Not in this ticket:** Recording intent and choices: `intent-and-choices`. Check results: `verify-command`. Undo action itself: `undo-a-job`. Learning from marks: `owner-profile`.

**Read more:** spec.md "Audit", "Owner control".

## Acceptance criteria

- [ ] The card shows intent, result, choices, evidence, cost and undo
- [ ] Good or wrong can be marked in the web UI, TUI and CLI
- [ ] Unaudited jobs are easy to find
- [ ] A notification links to the card
- [ ] A notification says when something merged, or did not and why
- [ ] The card links to the agent sessions, commit and PR
- [ ] Findings that need no action from the owner appear on the card, not in the inbox
