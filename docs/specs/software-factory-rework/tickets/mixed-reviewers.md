---
id: mixed-reviewers
title: Prefer a different model for review
blocked_by: [codex-agent, readable-reviews]
phase: Proof
status: ready-for-agent
---

**What to build:** Routing picks a reviewer other than the implementer.

## Context

**Why:** 11 of 16 reviewed jobs used the same model to implement and review; nothing excludes the author.

**Decided:** Routing prefers a reviewer other than the implementer and records reuse. The reviewer sees task, criteria, diff and verify result before the author's handoff. Owner approved independent review; multi-model panels on every job are out of scope. Notes proposed draft-only when no independent reviewer exists; the spec says only record it.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `route`, `refuses`, `matching_rule` in core/routing.rs; `try_candidate` in bin/worker/stage.rs; `render_prompt` in bin/worker/prompt.rs; core/prompts/review.md.

**Not in this ticket:** Adding codex: `codex-agent`. Verdict: `readable-reviews`. New fixer: `fix-with-new-agent`.

**Read more:** spec.md "Proof".

## Acceptance criteria

- [ ] With two models available, the implementer never reviews
- [ ] Reusing a model is recorded
- [ ] The reviewer sees request, diff and check results before the author handoff
