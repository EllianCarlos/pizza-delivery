---
id: untrusted-text
title: Mark outside text and hide secrets
blocked_by: [pure-settlement]
phase: Sandbox
status: ready-for-agent
---

**What to build:** Issues, PRs, logs and web pages are treated as data.

## Context

**Why:** Task text, handoffs, context, interruption notes and CI logs enter prompts raw; bot PR comments already reach agents. The PR body publishes the prompt and handoff, and the repository is public. No redaction exists.

**Decided:** Issues, PRs, logs and web pages are data and never give instructions. Remove secrets from artifacts, logs, memory and PR bodies. Notes suggest labelled delimiters with source, and blocking push on a secret hit. Delimiters only reduce odds; the sandbox is the real control.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `substitute`, `with_interruption_note` in core/prompt.rs; `assemble_context` in core/context.rs; `red_ci` in bin/worker/ship.rs; `render_pr_body` in core/ship.rs; `redact` in core/claude.rs (tool-call summaries only).

**Not in this ticket:** Confinement and MCP secrets: `working-sandbox`. Host checking: `known-hosts`.

**Read more:** spec.md "Other safety", "Sandbox", "Solution".

## Acceptance criteria

- [ ] Outside text is marked in every prompt
- [ ] Secret patterns are removed from artifacts, logs, memory and PR bodies
