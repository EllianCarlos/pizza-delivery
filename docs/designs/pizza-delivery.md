# pizza-delivery design spec

Design spec of `pizza-delivery`. It describes the code as it is; anything marked planned is not built (see `docs/philosophy.md`). The decisions come from the wayfinder map in the dotfiles repository (`docs/wayfinder/pizza-delivery/`), whose tickets hold the full reasoning. Vocabulary is defined in `GLOSSARY.md`.

## Purpose

`pizza-delivery "<prompt>"` enqueues a job. A local daemon runs parallel workers that triage the job, enrich it from memory (engram and mnemon), route each stage to a local agent CLI by rules and quota, and run disambiguate, spec, implement and review, then open a pull request and merge it when the auto-merge conditions hold. Agents never ask the human questions. Assumptions, unanswered questions and risks land in a feedback queue. The human replies, and each reply spawns exactly one follow-up job.

### Non-goals

- Multi-machine or distributed queue. The store interface stays swappable, nothing more.
- Remote access by any method other than the Cloudflare Tunnel with Cloudflare Access described below.
- Merging, sudo or rebuilds by an agent. Only the daemon merges, under the Auto-merge conditions.

## Architecture

- **Language and style**: Rust, functional style. Pure core: pure functions fold events into state (moving the remaining effect decisions out of the worker is planned); side effects (SQLite, subprocesses, git, transport) sit behind traits at the edges. `unwrap`, `expect` and `panic` are denied through workspace clippy lints. `thiserror` in the core, `anyhow` only in the binary.
- **Process shape**: one daemon schedules work and spawns one child process per running stage. systemd supervises only the daemon, as a socket-activated user unit (the socket is wanted by `sockets.target`), `Restart=on-failure`. The daemon binds `127.0.0.1` on a fixed port for HTTP and a unix socket for the CLI and TUI.
- **Clients**: the CLI, the TUI and the web UI are all clients of one daemon API. Request, response and view-model types are defined once in the core crate. The CLI and TUI send one JSON line per request over the unix socket; an HTTP/JSON adapter serves the browser. Server-sent events carry the live event stream to the web UI and the TUI.
- **Store**: operations only behind the `Store` trait (enqueue a job, including a follow-up of a parent; list jobs; read timelines and events; append an event; claim a stage, heartbeat and inspect leases). The implementation is SQLite in WAL mode with three tables: `events`, `jobs` and `leases`. Triggers reject `UPDATE` and `DELETE` on `events`.

## Ledger, artifacts and handoffs

- **Source of truth**: the append-only events table. Job and stage state derive by folding events. The `jobs` table is a projection; stages have no table.
- **Envelope**: ULID id, job id, optional stage id, per-job sequence, timestamp, actor (daemon, agent, human or remote-human), kind, typed payload. A global monotonic insertion rowid supports live tailing ("events after N").
- **Event kinds**: `event.rs` is the list.
- **Retention**: events are kept forever.
- **Artifacts**: files in `<data-dir>/jobs/<job-id>/stages/<n>-<stage>/` (review report, handoff, raw agent output, interruption notes, memory write-back list). The ledger indexes each with kind, relative path and sha256. The spec and its tickets are committed in the job's worktree. The `artifacts` command and the web UI document browser read the index.
- **Handoff document**: Markdown with required frontmatter and sections: goal, what was done, decisions made, assumptions, open questions, files touched, instructions for the next stage. Free text inside sections. The core validates it before a stage can succeed; an invalid handoff means retry or fail. The next stage receives the previous handoff in its prompt.
- **Feedback entries**: assumption, unanswered question or risk, each with text, severity and optionally confidence (0 to 100), alternatives, impact and evidence. `reply` targets one or more entries of one job and creates exactly one follow-up job whose context is the parent job, the answered entries and the reply text. Answered entries show "answered by <follow-up job>". `dismiss` is a separate event with no follow-up job. A reply never mutates the original job.

## Pipeline

### Stage catalog

Each agent stage is a self-contained prompt template in `crates/pizza-delivery-core/prompts/`; none invokes a skill. Every agent stage except memorize must write a valid handoff to succeed; the table lists what else is checked.

| Stage | Does | Output | Also checked |
|---|---|---|---|
| triage | daemon-run; decides repository, plan and budget | ledger events | - |
| investigate | gathers findings, told not to change code | handoff | - |
| disambiguate | resolves the repository and context, never asks | restated task, resolved references and assumptions | the deterministic check below; one retry with the same agent |
| spec | writes a spec and a ticket task graph | `spec.md` and tickets | required spec sections; tickets form a valid acyclic graph |
| implement | makes the change and runs the tests | commits | - (running the repository's tests from the daemon is planned) |
| review | reviews the branch against the task, spec and conventions | `review.json` decides, `review.md` for people | `review.json` is a readable verdict |
| act | carries out a prompt that names no project, from a scratch repository | handoff | - |
| fix | fixes blocking review findings or red CI | commits | - |
| ship | daemon-run; skipped when the branch changes nothing | draft PR, body rendered from the handoffs | auto-merged when allowed (see Auto-merge) |
| memorize | daemon-appended when a job ends | memory write-back list | write-backs reconciled; never blocks |

### Triage (stage zero)

- Input: raw prompt, options and optional `--repo`. Output: resolved repository (path, confidence, alternatives), ordered stage plan with a reason per stage, risk flags and a restated task. The plan, the per-stage budget estimates and any assumptions are recorded as ledger events.
- Repo resolution cascade: `--repo`, then a GitHub link in the prompt that matches a project's remote, then a project index (engram `sessions.directory` plus a `~/Projects` scan) matched by name or fuzzy search, then a model judgment over the top candidates. Low confidence takes the best candidate and logs an assumption. A prompt that matches no known project runs as an `action` in a scratch repository. Index lookup is deterministic Rust; the model only breaks ties.
- Plan templates: full feature (disambiguate, spec, implement, review, ship); bug fix (disambiguate, implement, review, ship); investigate-then-decide (investigate, disambiguate on whether a PR is needed, implement if yes, review, ship). The daemon may amend the plan (review fix, red CI) with ledgered `plan-amended` events, bounded by a maximum stage count (default 10). Report-only jobs run `investigate` alone and an action runs `act` alone; both end with a report artifact and no ship stage.
- Budget: triage assigns each stage a size tier (small, medium, large). Numbers come from ledger history (median tokens and wall time by stage type, tier and agent) with config defaults at cold start. Actuals are recorded beside estimates. The per-job budget cap defaults to 10 USD (`PIZZA_DELIVERY_BUDGET_CAP_USD`), with a 5,000,000 token cap for stages that report no cost (`PIZZA_DELIVERY_BUDGET_CAP_TOKENS`): an estimate above the token cap still runs with a high-severity feedback entry; actual usage above the cap ends the job as `needs-human` if stages remain.
- Triage options ("Additional Parameters"): optional, all-unset means the heuristics decide alone. Fields, in this order: `template` (the CLI and forms offer `full-feature`, `bug-fix`, `investigate`; replaces the keyword classification, except for a prompt that names no project), `report_only` (drops `implement`, `review` and `ship`), `max_stages` (1 to 10; keeps the leading stages, at least one), `context_hint` (free text, trimmed, up to 2000 characters, appended to the restated task as a `Hint:` line; it never changes the template), `risk_flags` (extra kebab-case flags merged after the heuristic ones, no duplicates), `model` (see the README). Options are hard overrides. When `template` differs from the heuristic result, triage records a low-severity `assumption` feedback entry naming both. Invalid values are usage errors (exit 2) from both submit and `--dry-run`. Options ride on `Request::Submit` and `Request::Triage`, are stored on the `job-submitted` event (absent key means none, so old ledgers replay), are projected onto the job and persisted in the `jobs.options` column.
- `context.md`: size-capped (about 8k tokens), sources listed. Relevant engram observations, a mnemon recall of global preferences, recent ledger history for the repo, and pointers to the repo's own conventions files.

### Stage prompts

- Every stage prompt starts with one fixed autonomy preamble (never ask the human; wherever an instruction says to ask, take the recommended answer and record it) and the confidence calibration, then the stage template, then the path and structure of the handoff to write.
- Templates are Markdown with `{{placeholders}}` filled by the daemon and a `version` in the frontmatter. They are embedded in the binary and overridable with `<data-dir>/prompts/<stage>.md`. The `agent-invoked` event records template name, version and rendered-prompt sha256.
- **Disambiguate**: replaces the old self-grill stage in the plan templates that change code. It never asks and never interviews itself. (1) It resolves and verifies the repository first: the task may give a path, a name or a PR or issue URL (read with `gh`), and the agent checks the repository has at least one commit, a default branch and a remote. Low confidence, or a prompt that names another project, is said in the restatement and recorded as an assumption instead of guessed silently (the failure it guards against: a matching-name repository with no commits). (2) It is told to gather context from engram, mnemon, the repository, linked URLs and PRs, and to search the web only when the task asks. (3) It restates the task in one paragraph (Goal) and lists the resolved references. (4) Every leftover ambiguity becomes an assumption with confidence, alternatives and impact; scope choices are flagged early as an assumption starting with `Scope:`. Only low-confidence, high-impact items reach the owner, as non-blocking inbox notes; the confidence gate still suppresses high-confidence items, and the handoff still goes to the next stage. (5) The handoff is checked deterministically (`disambiguate::validate`): `Repository`, `Default branch`, `Remote`, `Latest commit` and `Resolved references` lines under What was done, and Open questions empty; an unresolved repository needs no branch, remote or commit but must have an assumption about it. A failure retries once with the same agent (no escalation down the chain). The stage never routes to agy, which wrote no handoff on every earlier attempt at this stage. (6) It is capped at 60 seconds whatever the budget tier (unless `PIZZA_DELIVERY_STAGE_TIMEOUT_SECS` is set) and at 0.35 USD (`--max-budget-usd` on claude; adapters without a spend flag rely on the time cap). (7) Later stages (spec, implement, fix, review) receive the assumption list recorded so far in their prompt and must not re-record identical ones; the daemon also drops an assumption whose text matches an earlier one before it reaches the gate.
- **Spec and tickets**: no external tracker. The spec and its task-graph tickets are local Markdown files committed in the job's worktree (for example `docs/specs/<job-id>/spec.md` and `tickets/`). No `ready-for-agent` label and no seam check with a user; seams are stated in the spec with an assumption entry when unsure.
- **Implement**: one daemon stage. The prompt tells the agent to use its own subagents for independent tickets when it has them, and otherwise to work through them in order. The daemon does not schedule individual tickets.
- **Review verdict**: the reviewer writes `review.json`, which alone decides, and `review.md`, the same review for people. Every field of the JSON is required and no other is allowed: `decision` (`approve` or `reject`), `would_merge` (boolean), `does_what_was_asked` (`answer` yes or no, `why`), `code_quality` (`answer` good or poor, `why`), `findings` (`blocking`, `text`, `evidence`) and `criteria` (`text`, `result` met, not_met or not_verified, `proof`); no reason, evidence or proof may be empty. Approval needs approve, would_merge, yes, good, no blocking finding and no not_met criterion; anything else readable is a rejection and the fix stage is told why. Not-verified criteria do not block and are recorded as low-severity feedback. Minor style remarks are non-blocking and do not make quality poor. Both files are removed before every attempt. The first report of a stage is kept as `review-first.*`, even from an attempt with a bad handoff or one that was cut short, and a readable rejection from any attempt of the stage stands over a later approval. An unreadable verdict gets one format-only rewrite, then one new review that is given the first report, then the stage fails. An empty or cut-off report is not rewritten. A rewrite may approve only when the original was a whole object that says approve and nothing in either original file reads as a no; that check is deliberately cautious, since its cost is one more review. Reports saved before `review.json` are still read by their tagged findings.
- **Review-fix loop**: a rejected review makes the daemon plan a fix stage (implement, with the review report as handoff) and a re-review, capped at 2 fix rounds. After the cap, ship proceeds, remaining findings become high-severity risk feedback entries and the PR is not auto-merged. The loop never blocks on a human.
- **Interruption note**: when a stage is interrupted (timeout, crash, quota exhaustion, expired lease), the daemon commits uncommitted work as a WIP commit and writes an interruption-note artifact (stage, attempt, cause, detail, WIP commit). The next attempt receives it with the previous handoff.

## Agents, routing and quota

- **Agent definitions**: each agent CLI is one `AgentDefinition` in the core (command line, capabilities, output classification, models), run by one subprocess wrapper in the binary. See `docs/adding-an-agent.md` and ADR 0005. Raw CLI output is kept as an artifact.
- **Capability-based routing**: `disambiguate`, `spec`, `implement`, `review`, `fix` and `act` require the `skills` capability, which `claude`, `opencode` and `agy` declare and `hermes` does not. Other stages can use any agent. `pizza-delivery routing check` validates the routing file, prints each stage's resolved chain and flags stages without a capable candidate and models the CLI cannot list (best effort).
- **Routing rules**: declarative TOML in the daemon config, evaluated top to bottom. Rules match on stage, budget tier, target repo and required capabilities, and yield an ordered chain of candidates (agent plus model). The router is a pure function of the rules, the stage request, the quota snapshot and the time. Defaults ship with the tool; owner config overrides.
- **Quota**: `claude` uses the `rate_limit_event` stream proactively (skip a candidate above a configurable utilization threshold). opencode and `agy` are reactive: errors are classified by exit code and text, and quota exhaustion cools the agent down for a default backoff. Hermes quota errors are not recognised. Every quota signal is a ledger event; the router reads a projection of the latest snapshot.
- **Failure taxonomy**: transient (retry same candidate), quota exhausted (fall back), terminal provider error (fall back; fail if the chain is exhausted), timeout, crash, configuration error such as bad credentials (fail fast, never retried). Claude's exit code is never trusted alone; the result JSON (`is_error`, `subtype`) is checked too.
- **Fallback and parking**: stage-level. On quota exhaustion the next candidate restarts the stage from its input with an interruption note. If every candidate is exhausted the job is parked as waiting-for-quota until the earliest known reset (after a default backoff when unknown), then resumes on its own.
- **Usage accounting**: every invocation records normalized usage (tokens in and out, cost if reported, wall time, model, candidate position); unknown values stay empty. Only Claude output is parsed for usage today; the other adapters are planned.
- **Unobserved**: the quota-exhaustion output and exit codes of each CLI.

## Workers and isolation

- **Leases**: a small mutable operational table (holder, expiry, child process id and start time), heartbeated by the daemon. The ledger records only claimed, lease-expired and released. Rebuildable after a crash. The holder is a token unique to one claim (`daemon-<pid>/<ulid>`): every append, heartbeat and release of a running claim checks it, and a claim that finds its lease gone stops its agent and records no stage result. One exception lets it finish what it started: if it recorded its own stage result while it held the lease and the job has not been claimed since, it may still write what follows (shipping, job completed, failed or needs human).
- **Scheduling**: caps on running stages: global (`PIZZA_DELIVERY_MAX_RUNNING`), per agent (`PIZZA_DELIVERY_MAX_PER_AGENT`) and per repo (`PIZZA_DELIVERY_MAX_PER_REPO`), each 2 by default. Stages within a job are sequential. Queue order is priority, then submit time; `--priority` on submit; follow-up jobs default to high priority.
- **Worktrees**: one per job, reused across stages, at `<data-dir>/worktrees/<repo-slug>/<job-id>` on branch `pizza/<job-id>` from the repo's default branch; a prompt that links an open PR of the repository works on that PR's branch instead. A follow-up job branches from the parent's branch when it still exists. A completed, pushed, clean worktree is removed after a retention period (default 14 days). Failed jobs and any worktree with unpushed or dirty work are never deleted automatically.
- **Git safety**: the daemon serializes git administration per repo (worktree add and remove, fetch) with an in-process lock. The ship step (push the job branch, open the draft PR) is a deterministic daemon effect; agents only commit locally. Local git and gh credentials are the owner's.
- **Timeouts and retries**: per-stage defaults scaled by budget tier (triage 5 min, disambiguate 1, implement and fix 60, the rest 20), overridable with `PIZZA_DELIVERY_STAGE_TIMEOUT_SECS`. A timeout kills the process group. A timeout, crash or invalid handoff is retried once, or for as long as the chain has an agent not yet tried (each retry moves down it); disambiguate retries once with the same agent. Transient and quota failures are retried twice. There are at most 4 retries in total. There is no job-wide time cap.
- **Crash recovery**: on daemon start, and while running, stages with an expired lease have their orphaned process groups killed and are requeued as a new attempt carrying an interruption note; at the attempt cap the stage fails. Worktrees are kept.
- **Cancel and shutdown**: `cancel <job>` marks the job cancelled, so no further stage is claimed, and keeps the worktree. On shutdown the daemon stops claiming, allows a grace period, and leaves the rest to crash recovery.

## Safety and sandbox

- **Pluggable `Sandbox` trait** in the core (none, bubblewrap, systemd-run scope), selected in `<data-dir>/trust.json`, per repository or as the default. The default is none; sandbox by default is planned. Hard requirement: no sandbox may prevent the pipeline from using the tools it needs (git, gh, nix, devenv, cargo, agent CLIs, engram, mnemon, MCP servers, model-API network). At daemon start a selected profile is smoke-checked (git, gh, nix, devenv, cargo, an agent CLI, engram, mnemon, model-API network). No sudo is needed or granted.
- **Permissions**: agents run under the owner's existing agent permission rules. Merging is a daemon step, not an agent step.
- **Egress allowlist** is a sandbox profile property passed to the agent process.
- **Diff policy**: the daemon checks changed file names for CI workflows, git hooks, `.envrc`, devenv or flake files and install scripts. A match is recorded as a high-severity risk feedback entry and is not auto-merged; a pull request the daemon opens for it is a labelled draft.
- **Per-repo trust config** (allowed hosts, sandbox, push remote, memory limit) lives in the daemon's own config, never in the target repo.
- **Auto-merge**: after the ship step opens the draft PR, the daemon waits up to 20 minutes for every check, then merges (`gh pr ready`, then `gh pr merge --merge`; merge commit only) when all of these hold: the plan had a review stage whose final verdict approves it (see Review verdict); the diff policy is clean; checks pass and GitHub reports the PR mergeable; and, for a follow-up job, the parent job's PR, if it has one, is already merged. A PR with no checks is merged after a 60 second grace, except when a local `ollama/*` model wrote the code. Otherwise the PR stays open and a `pr-not-merged` event records why; a merge appends `pr-merged`. `PIZZA_DELIVERY_AUTO_MERGE=off` disables merging (default on). A merge check by a model or classifier is planned.
- **Red CI**: failing checks add one `fix` stage per job (and a re-review when the plan had a review). If the base branch fails the same checks, or that round does not clear them, the job ends as `needs-human`. A checks timeout or merge conflict leaves the job completed.
- **Audit**: per agent invocation the ledger records sandbox profile hash, mounts, egress allowlist and MCP activations; the ship step records the diff-policy result, pushed ref and PR URL.

## Dynamic MCP

- When a catalog is configured, sessions of agents that take an MCP config file (today only `claude`) get a broker MCP server, started by the agent CLI, with `mcp_list`, `mcp_activate(name)`, `mcp_deactivate(name)` and `mcp_call(server, tool, arguments)`. The broker sends `list_changed` after activation; `mcp_call` works without it.
- **Catalog**: `<data-dir>/mcp-catalog.toml`, with name, launch command, credential references, allowed stages and agents, required egress hosts, idle timeout, and a read-only or write-capable flag. Agents may activate only catalog entries. Auto-approved entries activate immediately; a non-auto or unknown request is denied and recorded as a feedback entry.
- **Lifecycle**: the broker starts each activated server as a child process over stdio (URL servers are planned). A server ends on explicit deactivate, at stage end, on idle timeout (default 10 minutes) or a maximum lifetime (default 1 hour). MCP servers the owner configures globally (engram, mnemon and similar) do not go through the broker.
- **Credentials** are referenced by name from a daemon-side secret source outside any repo, injected only into the MCP server process, never the agent's context.
- **Limits**: at most 3 broker-activated servers per stage; write-capable entries only in stages their entry allows. Full tool schemas load on activation.
- The ledger records every request, activation, denial with reason, deactivation with reason and per-server tool-call counts. Whether `claude` picks up `list_changed` end to end is unverified.

## Memory

- **Reads**: the daemon gathers engram and mnemon context at triage into `context.md` and records `context-read` events. Agents reach both stores through the owner's own setup. Passing the gathered context to stage prompts is planned.
- **Write-back**: a final `memorize` stage, appended by the daemon when a job completes, fails or needs a human (not when cancelled). An agent only writes a plan file of entries; the daemon reads it and calls the engram and mnemon CLIs itself. It never blocks (a failure adds a risk feedback entry).
- **What counts as durable**: the prompt asks to save little: one job summary, conventions, bug fixes, architecture facts, what failed and why, directives and cross-repo facts; never guesses or assumed owner preferences. The daemon saves a directive only on a follow-up job (one spawned by a reply).
- **Routing**: directives and cross-repo facts go to mnemon, everything else to engram, never both. The engram project name is the repository directory name.
- **Duplicates and contradictions**: the daemon searches first and matches by topic. Identical content is left alone. A different entry it did not write is never overwritten: it adds a risk feedback entry and skips the write. Its own earlier entry is updated (engram: same topic key; mnemon: save the new one and forget the old).
- **Audit**: reconcile by querying each store for entries tagged with the job id (catching mid-run saves), emit one `write-back` event per entry, and write a `memory-writeback` artifact. There is no pizza-delivery command to forget; the owner retracts with their own tooling.

## Surfaces

### CLI

- `pizza-delivery "<prompt>"` submits, prints the short id and exits. Flags: `--repo`, `--priority`, `--model`, `--dry-run` (triage only), `--json`. `--file` and `--follow` are planned.
- Additional Parameters flags, grouped under that heading in `--help`: `--template <full-feature|bug-fix|investigate>`, `--report-only`, `--max-stages <n>`, `--context <text>`, repeated `--risk <flag>`; `--model <spec>` is described in the README. None are required; with none set the request carries no `options` key. `--dry-run` shows their effect.
- Web and TUI submit forms: both show a collapsed "> Additional Parameters" expander under the prompt with template, report only, max stages, context hint, risk flags and model. Collapsed (or every field empty) sends no `options` key; expanded sends only the filled fields. `POST /api/jobs` accepts the same `options` object as the socket `Request::Submit` and goes through the same handler validation, so invalid values are HTTP 400 `usage` errors. Both preview triage without enqueuing: the web with its preview button, the TUI with `Ctrl-p`. Web: the Submit modal in `web/src/App.tsx` (`web/src/options.ts` builds the body). TUI: `n` opens the form; `Tab`/`Down` and `Up` move between fields, `Enter`, `Space`, `Left` or `Right` toggle the expander, `Space` toggles report only, `Enter` elsewhere submits, `Esc` cancels.
- Ids: commands that take a job or entry accept a unique ULID prefix (like git) and `@last`; ambiguity lists matches and exits 3.
- Commands: `status [<job>] [--quota]`, `inbox`, `inbox show`, `inbox dismiss`, `reply <job or entries...> [-m <text>]` (opens `$EDITOR` when the text is omitted), `events`, `artifacts`, `cancel <job>`, `conciliate`, `insights`, `suppressions`, `routing check`, `daemon`, `stop`, `install-service`, `completions <shell>`, `tui`. `show`, `logs` and `open` are planned.
- Human tables on a TTY, JSON lines with `--json` or when piped. Exit codes: 0 success, 1 general error, 2 usage, 3 not found or ambiguous, 4 daemon unreachable (after the CLI tried to start one), 5 reserved for an unsuccessful job under the planned `--follow`. `completions <shell>` prints shell completions.

### Notifications

A `Notifier` trait; `notify-send` for mako first. Normal urgency: job completed (with PR link) and new high-severity feedback. Critical: job failed or ended `needs-human`. Low: a job parked on quota longer than 15 minutes. Coalesced to at most one per job per state; clicking opens the job's web UI page; each event type can be muted; a failed notification is logged and never fails a job.

### Views and web UI

- **Views** over the same jobs: Table, Board (jobs grouped by state: queued, running, waiting-for-quota, needs-human, completed, failed, cancelled) and Pipeline (one lane per job, one segment per stage; the TUI sizes segments by estimate). A control switches between them. The detail panel (stages, feedback, artifacts) is shared. The inbox is the feedback card list with reply-and-spawn-follow-up and dismiss. The web event stream is filterable by event family.
- **Web UI**: TypeScript on Bun with Cloudscape (React). Writes are submit, reply, dismiss, cancel and push subscription.
- **API**: read projections that already match the views (jobs by state, per-job stage plan with estimates, feedback list, events since a sequence, quota) plus submit, reply, dismiss, cancel, and one live event stream. View models are pure functions of the ledger projections defined once in the core crate; TypeScript types are generated from them with `ts-rs`, committed under `web/src/generated/`, and CI fails on drift.

### Remote access

Off by default and owner-only. A Cloudflare Tunnel (`cloudflared`) maps a hostname (`pizza.elliancarlos.com.br`, assuming that domain is on Cloudflare) to the daemon's `127.0.0.1` HTTP adapter; Cloudflare Access is the mandatory identity layer. The tunnel is run by the owner's host configuration, not by this repository. pizza-delivery never starts `cloudflared`; it reads `PIZZA_DELIVERY_REMOTE` and `PIZZA_DELIVERY_ACCESS_*` from the environment or `remote.env` in the config directory.

- **Enforcement**: a request carrying Cloudflare headers (`Cf-Ray`, `Cf-Connecting-Ip`) must carry a valid `Cf-Access-Jwt-Assertion`, or it gets 401. The daemon checks the signature against the team's cached public keys (refreshed on an unknown key id), `aud`, `iss`, expiry and the email allowlist. A request without Cloudflare headers is a local client, trusted as before.
- **Known hosts**: every HTTP request, reads included, needs exactly one `Host` header or it gets 403. Loopback names (`localhost`, `127.0.0.0/8`, `[::1]`, any port) are accepted. Any other name is accepted only on a request with a verified assertion, and when `PIZZA_DELIVERY_REMOTE_HOST` (a bare host name, in the environment or `remote.env`) is set it must be that name. The unix socket is not affected.
- **Permissions**: the allowlisted identity may read, reply, dismiss, cancel and submit. Remote submits are rate-limited (default 10 per minute, `PIZZA_DELIVERY_REMOTE_SUBMIT_LIMIT`); `PIZZA_DELIVERY_REMOTE_SUBMITS=off` turns them off.
- **Browser safety**: endpoints that take a body require a JSON content type; a state-changing request that is remote or sends an `Origin` also needs that `Origin` to match the host and an `X-Pizza-Client` header. No permissive CORS.
- **Ledger**: a remote-human actor kind carrying the Access email and Cf-Ray id. Rejected authentications become `auth-rejected` events aggregated per time window.
- **Startup guard**: enabling remote access with an empty email allowlist or a missing `aud` tag fails daemon startup. The unix-socket CLI and the TUI are unchanged.
- **PWA**: the daemon serves a manifest, icons and a service worker that caches only the app shell. Offline shows a stale read-only snapshot; there is no offline write queue in version one. At phone width the inbox is the landing page and the three job views stay reachable.
- **Web Push**: VAPID keys are generated on first start (private key in the data directory, mode 0600). Subscriptions live in a file in the data directory. A `WebPushNotifier` implements `Notifier` with the same urgency mapping and coalescing as mako. Payloads carry only job id, state and a short title. Clicking opens the job page. iOS needs the PWA installed (16.4 or later).

### TUI

A `pizza-delivery tui` subcommand of the binary, behind a default-on cargo feature, using ratatui with crossterm. It is a daemon client that deserializes the same view models and folds live events with code from the core; on reconnect it resumes from its last sequence number and reloads if the history no longer matches. Views: table, board, pipeline and inbox, with a detail panel that lists recent events. Keys: arrows or `hjkl`; `g`/`G` first and last; `1`/`2`/`3`/`4` pick a view and `Tab` cycles them; `Enter` detail; `n` new job; `r` reply (opens `$EDITOR`); `d` dismiss; `c` cancel with confirmation; `o` opens the web page, `p` the PR; `q` quits. Running `pizza-delivery` with no arguments on a TTY opens it; off a TTY with no arguments it prints help and exits 2. It honors `NO_COLOR`, requires at least 80x24, uses ASCII fallbacks without a UTF-8 locale, and is tested with ratatui `TestBackend` snapshots.

## Repository, build and packaging

- **Repo**: `EllianCarlos/pizza-delivery`, MIT OR Apache-2.0.
- **Layout**: `crates/pizza-delivery-core` (pure, publishable), `crates/pizza-delivery` (binary with daemon, CLI and `tui` feature), `web/` (Bun, React, Cloudscape), `crates/pizza-delivery-core/prompts/` (stage templates embedded in the binary), `docs/` (this spec, glossary, ADRs), plus `devenv.nix`, `flake.nix`.
- **Web assets** are embedded in the binary. The crates.io package includes a prebuilt `web/dist` generated at release time, not committed to main. Bun is needed only for development and for the Nix and release builds. The bundle uses content-hashed file names and is precompressed (brotli and gzip) at build time; the server picks a variant from `Accept-Encoding`, sends `Vary: Accept-Encoding`, marks hashed files `Cache-Control: public, max-age=31536000, immutable` and `index.html` and `sw.js` `no-cache`. The service worker's cache name and precache list are rewritten per build so a deploy reaches open clients without a hard refresh. `GET /api/jobs/{id}/detail` returns the job detail plus its artifact list in one response; the older per-resource endpoints stay.
- **Nix**: the flake builds with crane (cached dependencies, web build as a separate derivation embedded in the binary) and exposes `packages.default`, `overlays.default` and `homeManagerModules.default`. The module adds `services.pizza-delivery` with `enable`, `package` , a `settings` attrset rendered to `routing.toml` and an `environment` attrset, and a user socket and service pair (the socket is wanted by `sockets.target`).
- **Releases**: a tag `vX.Y.Z` triggers GitHub Actions that publish `pizza-delivery-core` then `pizza-delivery` to crates.io, build release binaries for Linux (x86_64, aarch64) and macOS with checksums and an installer script, and update a Homebrew tap. AUR and other managers come later. `install-service` writes the systemd user units for non-Nix Linux users; macOS runs the daemon manually until launchd support exists. SemVer, starting at 0.x.
- **CI**: fmt, `clippy -D warnings`, tests, `nix build`, `nix flake check`, web typecheck and the type-drift check.

## Verify early

These were reported by research subagents or are defaults, not tested:

- Quota-exhaustion shapes and exit codes for each agent CLI. Capture real failing-run fixtures before trusting any classifier.
- Whether `claude` picks up a broker's `list_changed` end to end.
- Timeout, retry, cap and cooldown numbers against real runs.

## Decision index

Tickets in the dotfiles repository, `docs/wayfinder/pizza-delivery/tickets/`: headless agent CLIs and quota; memory enrichment access paths; language and daemon architecture; ledger, feedback and handoff schema; sandbox and injection safety; mid-run MCP activation research; agent adapters and routing rules; parallel workers and worktree isolation; triage and budget estimate; dynamic MCP activation and catalog; CLI surface and notifications; web UI screens and API; TUI client and shared view models; stage definitions and prompt templates; memory write-back protocol; repo bootstrap and packaging.
