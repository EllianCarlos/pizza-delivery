---
id: known-hosts
title: Local API accepts only known hosts
blocked_by: []
phase: Safe merging
status: merged
---

**What to build:** Requests with an unknown host name are refused, for reads and writes.

## Context

**Why:** Any request without Cloudflare headers is trusted as local, and writes compare Origin with Host, both set by a DNS-rebinding page. Reads and the event stream have no origin check. Confirmed by code, not exercised.

**Decided:** Allow only localhost, 127.0.0.1 and the configured remote name, on every route, reads included; unix socket keeps working. Remote access stays fail-closed. Describe the fix neutrally in public text until deployed. Notes also suggest a per-install token for local writes (not in the ticket criteria).

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `write_allowed`, `authenticate`, `is_remote` in bin/remote.rs (`x-forwarded-host`/`host` read near the end); `route`, `connection` in bin/http.rs; crates/pizza-delivery/tests/remote.rs, tests/http.rs.

**Not in this ticket:** Sandbox and secrets: `working-sandbox`, `untrusted-text`.

**Read more:** spec.md "Other safety".

## Acceptance criteria

- [ ] Unknown hosts are refused on every route
- [ ] Localhost, the configured remote host and the unix socket keep working
