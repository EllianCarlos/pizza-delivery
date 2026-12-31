---
id: agent-instructions
title: Agent instructions, code style and philosophy
blocked_by: []
phase: Ground rules
status: merged
---

**What to build:** An agent can work in this repository with no other guidance. The twelve rules become the philosophy document, and existing docs match the code.

## Context

**Why:** AGENTS.md holds only three pointers: no build, test or lint command, layout, invariant or definition of done, and there is no code style, so review uses the model's own taste. Docs contradict code (merging non-goal, container sandbox, missing commands, `prompts/` location, limits). docs/agents/issue-tracker.md says `gh` is not on PATH, but it is.

**Decided:** The twelve rules under "Solution" become the philosophy document. The code style records patterns the code already follows. Reword the non-goal as: agents never merge; the daemon may.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): AGENTS.md, docs/designs/pizza-delivery.md (Non-goals, Auto-merge, Safety), README.md, GLOSSARY.md, docs/adr/0001 and 0002, docs/agents/issue-tracker.md, flake.nix description, `.github/workflows/ci.yml`.

**Not in this ticket:** Server-side protection of `main` is an owner action with no ticket. Owner rules injected into prompts: `owner-profile`.

**Read more:** spec.md "Ground rules", "Solution".

## Acceptance criteria

- [ ] AGENTS.md has exact CI commands, module map, invariants, forbidden actions and a definition of done
- [ ] A code style document records patterns the code already follows
- [ ] Design, README, glossary and ADRs no longer contradict the code on merging, sandbox, commands, tables or limits
