---
id: one-config
title: One checked config file
blocked_by: [storage-location]
phase: Personalization
status: ready-for-agent
---

**What to build:** Global settings and repository profiles live in one file.

## Context

**Why:** About 50 `PIZZA_DELIVERY_*` variables, most undocumented; an invalid number silently becomes the default (a token cap written `5M` stays at 5,000,000); config is read once at startup.

**Decided:** One TOML file with global settings and repository profiles (verify command, merge mode merge/draft/report, limits, models, review strictness, style, protected paths), outside target repos; env stays as override; invalid values stop startup or are rejected on reload. Show value and source.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `Config::from_env`, `from_lookup`, `number`, `remote_env_path`, `load_routing` in bin/config.rs; `with_override` in core/prompt.rs; `templates` in bin/worker/prompt.rs; `with_owner` in core/routing.rs; `load_trust` in bin/sandbox.rs.

**Not in this ticket:** Data locations: `storage-location` (done first). Owner profile: `owner-profile`. Using the verify command: `verify-command`.

**Read more:** spec.md "Personalization", "Proof".

## Acceptance criteria

- [ ] Invalid values are reported with their location
- [ ] Each effective value shows its source
- [ ] Changes apply without stopping jobs
- [ ] Invalid prompt overrides are reported
- [ ] A repository profile holds verify command, merge mode, limits, model preferences, review strictness, style notes and protected paths
