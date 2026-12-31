---
id: ui-acceptance
title: Pass the UI acceptance test
blocked_by: [steer-jobs, undo-a-job, owner-profile, cost-metrics, explain-decisions, live-output-and-logs, working-sandbox, quick-track, review-first]
phase: Owner control
status: ready-for-agent
---

**What to build:** The scenarios in uat.md pass on web, phone and TUI.

## Context

**Why:** The web UI was never run in a browser in the review; cancel has no confirmation, buttons lack busy state, CI shows "ok" when unknown, and keyboard gaps exist.

**Decided:** Scenarios are in `docs/specs/software-factory-rework/uat.md`, based on Nielsen's ten heuristics (owner asked for this): web at desktop and phone width, TUI for marked ones, isolated daemon with fake agents and seeded jobs. Pass: all completed, nothing rated 3 or 4; the owner audits. Keyboard only, screen-reader names, WCAG AA.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): web/src/panels.tsx (`DetailPanel`, `InboxPanel`), web/src/views.tsx, web/src/App.tsx, bin/tui/ui.rs; `ci_red` in core/view.rs.

**Not in this ticket:** Each feature is built in its blocker tickets (`steer-jobs`, `undo-a-job`, `quick-track`, `review-first` and others); fix only what the test finds.

**Read more:** spec.md "Testing Decisions".

## Acceptance criteria

- [ ] Every scenario is completed
- [ ] No problem is rated 3 or 4
- [ ] The report has screenshots
