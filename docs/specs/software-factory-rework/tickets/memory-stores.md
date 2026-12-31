---
id: memory-stores
title: Memorize the way the owner uses engram and mnemon
blocked_by: [agent-definitions]
phase: Personalization
status: ready-for-agent
---

**What to build:** Repository facts go to engram, owner and cross-repository facts to mnemon, using each store's own fields, and later jobs receive them.

## Context

**Why:** Memorize writes blind and matches only identical topics; no importance or entities are sent; a failed search can create a duplicate; triage gathers memories into context.md but no worker prompt gets it.

**Decided:** Repository facts to engram, owner and cross-repository facts to mnemon; look before writing; create, update or skip; update only what the factory wrote and show conflicts; both stores behind one memory port. Audit-confirmed preferences go to mnemon, linked to the profile. Owner: follow how they use both.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `decide`, `prompt`, `engram_topic_key`, `parse_engram_search` in core/memorize.rs; `memory_search`, `memory_write`, `memorize` in bin/worker/memorize.rs; `EngramSource`, `MnemonSource`, `record_context` in bin/triage.rs; `render_prompt` in bin/worker/prompt.rs.

**Not in this ticket:** Profile and rules: `owner-profile`. Secret redaction in memory: `untrusted-text`.

**Read more:** spec.md "Memory".

## Acceptance criteria

- [ ] The agent sees related memories before it chooses create, update or skip
- [ ] mnemon writes carry importance, entities and category; engram writes carry type and topic key
- [ ] A failed search never leads to a write, and the failure is shown
- [ ] Memories the factory did not write are left alone, and conflicts appear in the job's feedback
- [ ] Relevant memories reach the worker prompt, within a size limit
- [ ] Tests use fake stores and never touch the real ones
- [ ] The brief that triage assembles reaches every worker by path
