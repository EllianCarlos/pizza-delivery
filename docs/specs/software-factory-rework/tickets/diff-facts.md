---
id: diff-facts
title: Notice sensitive changes, even when renamed
blocked_by: [factory-end-to-end-test]
phase: Safe merging
status: rejected
---

**What to build:** The daemon lists the sensitive files a change touches and passes that list to the merge check.

## Context

**Why:** the current policy misses renames and several files that run code.

**Decided:** the owner does not want sensitive files alone to stop a merge; they are fine when the request called for them. The list is evidence for the merge check.

**Starting points** (as of 1302039): `DiffPolicy` and `is_sensitive` in the core `ship.rs`.

**Read more:** spec.md "Other safety" and "Auto-merge".

## Acceptance criteria

- [ ] Both sides of a rename are checked
- [ ] CI workflows, build scripts, package scripts and agent instruction files are listed
- [ ] Only paths the owner set as protected always block a merge
- [ ] The list is recorded with the merge decision
