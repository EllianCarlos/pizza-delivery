---
id: owner-profile
title: Learn the owner
blocked_by: [audit-card, memory-stores]
phase: Audit
status: ready-for-agent
---

**What to build:** Goals, preferences and rules shape every stage and grow from audits.

## Context

**Why:** The factory has nowhere to hold the owner's rules, style or preferences. Every dismissal becomes a permanent suppression rule; 131 of 146 came within a minute, which looks like inbox clearing.

**Decided:** A readable file of goals, preferences and learned rules, each linked to its audit; every stage receives it. Owner rules as Markdown in the config directory, one global and one per repository, size-limited, hash recorded. A repeated correction becomes a rule at once. Dismiss means only dismiss.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `rules`, `matching` in core/suppress.rs; `dismiss` path in bin/handler.rs; `render_prompt` in bin/worker/prompt.rs; `substitute`, `render` in core/prompt.rs. No profile code located.

**Not in this ticket:** Marks and card: `audit-card`. Store writes: `memory-stores`. Config file: `one-config`.

**Read more:** spec.md "Audit", "Personalization".

## Acceptance criteria

- [ ] Every stage prompt includes the profile, within a size limit
- [ ] A wrong mark with a comment adds a rule linked to that audit
- [ ] The owner can read, edit and remove entries
- [ ] Dismissing an entry only closes it
- [ ] A repeated correction becomes a rule at once and is listed in the audit
- [ ] Owner rules can be written as Markdown files, one global and one per repository, and their hash is recorded with each run
