# AGENTS.md

pizza-delivery queues a prompt, runs local agent CLIs on it stage by stage, and ships a pull request. Rust workspace plus a TypeScript web UI. Vocabulary: `GLOSSARY.md`.

- Before changing behaviour, read `docs/philosophy.md`: the rules the factory follows, and which ones are still planned.
- Before writing code, read `docs/code-style.md`.
- Before changing how a stage, merge or surface works, read the matching section of `docs/designs/pizza-delivery.md` and `docs/adr/`.

## Commands

These are the CI checks (`.github/workflows/ci.yml`). Run them from the repository root.

```sh
(cd web && bun install --frozen-lockfile && bun run typecheck && bun test && bun run build)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# generated TypeScript is committed and current
cargo test -p pizza-delivery-core --lib
git diff --exit-code -- web/src/generated
test -z "$(git ls-files --others --exclude-standard web/src/generated)"
# CI's second job
nix build .#default --print-build-logs
nix flake check --print-build-logs
```

Build `web/` before the Rust binary: without `web/dist` the binary embeds a placeholder page.

## Module map

```mermaid
flowchart LR
  CLI["CLI and TUI (main.rs, tui/)"] -->|unix socket| D["server.rs, handler.rs"]
  Web["web/"] -->|HTTP and SSE| H["http.rs"]
  H --> D
  D --> Core["pizza-delivery-core: pure decisions, types, agents/"]
  D --> W["worker/: runs stages, ships"]
  W --> Core
  W --> E["agent.rs, git.rs, sqlite_store.rs, sandbox.rs, mcp_broker.rs"]
```

`crates/pizza-delivery/src/` is the binary (edges); `crates/pizza-delivery-core/src/` is the core. Stage prompt templates are in `crates/pizza-delivery-core/prompts/`.

| To change | Start in (core, then binary) |
|---|---|
| Ledger events, job and stage state | `event.rs`, `job.rs`, `stage.rs`; `sqlite_store.rs` |
| Which stages a job gets | `triage.rs`; `triage.rs` |
| Which agent and model run a stage | `routing.rs`, `quota.rs`; `worker/stage.rs` |
| An agent CLI: command, capabilities, output parsing | `agents/`; `agent.rs` (see `docs/adding-an-agent.md`, ADR 0005) |
| Retries, timeouts, budget | `resilience.rs`, `budget.rs`; `worker/mod.rs`, `worker/record.rs` |
| Handoffs, review, confidence gate | `handoff.rs`, `review.rs`, `gate.rs`; `worker/accept.rs` |
| PR, merge, red CI | `ship.rs`; `worker/ship.rs`, `git.rs` |
| Memory write-back | `memorize.rs`; `worker/memorize.rs` |
| API shapes and view models | `api.rs`, `view.rs`; `web/src/generated/` follows |
| Settings | `config.rs` (binary) |

## The loop today

```mermaid
flowchart LR
  T[triage] --> D[disambiguate] --> S[spec] --> I[implement] --> R[review]
  R -->|blocking finding, max 2 rounds| F[fix] --> R
  R --> P[ship: draft PR, wait for CI]
  P -->|conditions hold| M[merge]
  P -->|red CI, once| F
  P --> Z[memorize]
```

This is the full-feature plan. Bug fix skips spec; investigate, report and action plans differ (`triage.rs`).

## Invariants

- The `events` table is append-only (database triggers). Never rename or remove an event kind. A new event field has a serde default, so old ledgers still load.
- The core does no I/O. Effects go through traits, implemented in the binary.
- `unwrap`, `expect` and `panic` are denied; `unsafe` is forbidden (workspace lints).
- Types in `web/src/generated/` come from the core through `ts-rs`. Change the Rust type, run the core tests, commit the output.
- Agents commit locally. The daemon pushes, opens the PR and merges, with a merge commit.
- Trust settings live in the daemon's own files, never in the target repository.
- The HTTP adapter binds `127.0.0.1` and accepts only known hosts. Remote access is off by default and fails closed.
- Claude is always started with `--model`.

## Forbidden

- Running a daemon against the owner's data. For a manual run set `PIZZA_DELIVERY_DATA_DIR`, `PIZZA_DELIVERY_SOCKET`, `PIZZA_DELIVERY_HTTP_PORT` and `XDG_CONFIG_HOME` to temporary values first.
- Editing the live ledger or live config.
- Pushing to `main`, force-pushing, or merging a PR the owner did not ask you to merge.
- Weakening or deleting a test to make it pass.
- Committing secrets, private prompt or ledger text (fixtures included), or `.opencode/`.
- Describing an unfixed security gap in code, commits, issues or PRs: this repository is public.

## Done

- A behaviour test failed before the change and passes after it, at the highest existing seam (`crates/pizza-delivery/tests/`, real binary with fake agents, when the behaviour is observable there).
- All commands above pass.
- Docs that describe the changed behaviour are updated; planned behaviour is marked as planned.
- Commit subject has a conventional prefix and says what the user will notice.

## Agent skills

### Issue tracker

GitHub Issues on `EllianCarlos/pizza-delivery`, via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default canonical labels (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.
