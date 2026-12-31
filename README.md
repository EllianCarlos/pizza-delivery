# pizza-delivery

Autonomous prompt queue: `pizza-delivery "<prompt>"` enqueues a job that local AI agents triage, spec, implement and review, ending at a pull request.

## Auto-merge

After the review stage passes, the daemon marks the job's PR ready and merges it with `gh pr merge --merge` (a merge commit, never a rebase-merge). It merges only when all of these hold; otherwise the PR stays open and a `pr-not-merged` ledger event records the reason (shown in the job detail's event list):

- the plan had a review stage and its final verdict (`review.json`) approves it, would merge it, says yes to whether it does what was asked and good to code quality, and has no blocking finding and no unmet acceptance criterion;
- the diff does not trip the diff policy (CI workflows, git hooks, `.envrc`, devenv or flake files, install scripts); those PRs are not auto-merged, and the ones the daemon opens stay labelled drafts;
- CI checks pass and the PR's mergeable state is clean (pending checks are awaited for up to 20 minutes);
- for a follow-up job, the parent job's PR is already merged (stacked PRs merge dependencies first).

Set `PIZZA_DELIVERY_AUTO_MERGE=off` (also `0`, `false`, `no`) to disable it; it defaults to on. A merged PR is recorded as a `pr-merged` event.

Submit forms with a collapsed "> Additional Parameters" group (template, report only, max stages, context hint, risk flags):

- CLI: `pizza-delivery --help` lists the flags under "Additional Parameters".
- TUI: `pizza-delivery tui`, then `n` for a new job (Tab moves, Enter on the expander toggles it, Enter submits, Esc cancels).
- Web: open the web UI (default <http://127.0.0.1:7878/>), choose "Submit a job" and expand "Additional Parameters".

## Deploying

`scripts/deploy.sh` rolls the user service forward to `origin/main`: it syncs the deploy checkout (default `~/Projects/pizza-delivery-deploy`), builds `web/` with bun and the release binary with cargo (honouring a redirected cargo target dir), installs the binary atomically at the path in the unit's `ExecStart`, restarts `pizza-delivery-daemon.service`, and verifies that the new pid listens on `127.0.0.1:7878`, the unit is active and `/app.js` is non-empty. Every step fails loudly with its own message.

```sh
scripts/deploy.sh                    # build, install, restart, verify
scripts/deploy.sh --no-restart       # build and install only
scripts/deploy.sh --deploy-dir DIR --unit UNIT --port PORT
```

It expects `git`, `bun`, `cargo`, `curl`, `systemctl` and `ss` on PATH (for example `devenv shell -- scripts/deploy.sh`). The deploy checkout is hard-reset to `origin/main`; keep no local work in it.

## Routing

Which agent runs a stage comes from a TOML routing file (`PIZZA_DELIVERY_ROUTING`, else `~/.config/pizza-delivery/routing.toml`; absent means claude only). Each `[[rules]]` entry matches on `stage`, `tier`, `repo` and `requires`, and gives an ordered `chain` of `{ agent, model }`; agents are declared under `[agents.<name>]` with an `adapter` (`claude`, `opencode`, `hermes`, `agy`) and a `command`. `quota_threshold` (0 to 1, default 0.9) skips an agent proactively once its utilization reaches it. Each adapter is one definition in the code; [docs/adding-an-agent.md](docs/adding-an-agent.md) lists the steps to add one.

Which model a stage runs on is decided in this order: the job's own `model` option (`--model`, or Model in the web and TUI forms; see below), then a model named in the `[[rules]]` chain, then the first matching row of the `[[models]]` table, then the built-in default (`haiku` for triage and memorize, `sonnet` for everything else). Claude is never started without `--model`, so the CLI's own default (which may be Opus) never applies by accident. Each `[[models]]` row may set `stage`, `template` (`full-feature`, `bug-fix`, `investigate`, `report`), `risky` (true or false), `risk_flag`, `repo` and `agent` (default `claude`), plus the `model` it picks; unset conditions match anything:

The job `model` option is a comma-separated spec: an optional default for every stage, then `stage=value` entries. A value is a Claude name (`haiku`, `sonnet`, `opus`, `claude-*`; Claude candidates only), an alias, or `agent:model`. Aliases map a tier to each agent's own model: `fast`, `balanced` and `deep` are built in for Claude (`haiku`, `sonnet`, `opus`), and the routing file extends them per agent under `[aliases.<name>]` (`routing check` lists them and verifies the models). `agent:model` pins that agent's model. A `stage=agent:model` entry also puts that agent first for the stage, with the rest of the chain behind it as fallback, so for example `balanced,implement=opencode:opencode/deepseek-v4.1-flash-free` implements on the free opencode model and spec, review and the rest stay on the routing chain; if the pinned agent fails or is out of quota the stage falls through to the next candidate. A name that maps to no configured agent is ignored, with an assumption recorded on the job.

```toml
[[models]]
stage = "review"
risky = false
model = "haiku"

[[models]]
risk_flag = "production"
model = "opus"
```

The skill-driven stages (disambiguate, spec, implement, fix, review) run on `claude`, `opencode` and `agy` (except disambiguate, which is never routed to `agy` because it wrote no handoff there; the stage is capped at 60 seconds and 0.35 USD): the daemon renders each stage template into one self-contained prompt, so any CLI that takes a prompt argument can follow it without installed skills. Subagents stay claude-only (other agents work tickets sequentially), and `hermes` is still limited to the cheap stages because its prompt handling is unverified.

A chain moves to its next candidate when an agent is out of quota or hits a provider error. When a stage is retried after bad work (an invalid handoff, a timeout or a crash), the retry starts one candidate further down the chain, so a cheap or local model first in the chain gets one try before the next agent takes over. Such a retry is allowed while the chain still has an agent that has not tried (within the total of 4 retries), so escalation can reach the last candidate. To run a local model, declare a second opencode agent (for example `[agents.local]`) and give it an `ollama/<model>` from your opencode config, so quota signals from cloud opencode models never skip it. Each fix round after the first also starts one agent further down its chain, since review rejected the previous round. Work written by a local `ollama/*` model in implement or fix never auto-merges in a repository that reports no CI checks: review alone is not enough, so the PR is left open.

`pizza-delivery routing check` loads the file the way the daemon does and prints the resolved chain per stage and the quota threshold. It exits non-zero for a bad file (naming the file and field, for example `rules[1].chain[0].agent`) or a skill stage with no skills-capable candidate. It also warns, without failing, about models that `opencode models` or `agy models` do not list. The daemon refuses to start on the same errors.

### Model decider trial

Set `PIZZA_DELIVERY_SHADOW_MODEL` (an Ollama model such as `qwen3.5:4b`) to ask a local model, once per job before the first agent stage, which Claude model each stage should use. It follows the SOP in `PIZZA_DELIVERY_TRIAGE_SOP` (default `triage-sop.md` next to the routing file). Ollama is reached at `PIZZA_DELIVERY_SHADOW_URL` (default `http://localhost:11434`). Jobs are split by a hash of their id: `PIZZA_DELIVERY_DECIDER_LIVE_PERCENT` (default 50) of jobs without risk flags run the decider's picks (haiku or sonnet only), the rest are the control group, and jobs with risk flags are always control. The decision is stored as the `model-decider` artifact; at job end a `model-shadow` artifact compares the picks with the models that ran, their cost and the outcome. The decider's pick comes after the job, chain and `[[models]]` choices.

### Red CI fix round

If a PR's checks fail, the job runs one automatic `fix` stage fed with the
failing check names and the tail of their logs, is re-reviewed, pushes to the same branch and
waits for CI again. It skips the round (and goes to `needs-human`) when the
same checks already fail on the base branch, or when the first round did not
clear them.

### Follow-ups on a pull request

When the prompt links an open pull request of the resolved repository (for
example `fix https://github.com/o/r/pull/7`), the job works on that PR's own
branch and pushes to it, so the work lands on the same PR instead of opening
a new one. Closed PRs and PRs from forks get a fresh `pizza/<job>` branch.

### Jobs without a repository

A prompt that matches no known project runs as an `action`: one `act` stage in a fresh scratch repository under the data dir, with your home directory writable if a sandbox profile is selected, ending in a report with no pull request. The job records a medium-severity assumption saying so; if a project was meant, resubmit with `--repo`. A mistyped `--repo` is still rejected at submit.

### Waiting for CI

After the draft PR is opened, the daemon always waits (up to 20 minutes) for every automatic check to finish, whether or not the PR is eligible to auto-merge. If any check fails, the PR stays open, a `pr-not-merged` event records the failing checks, and the job ends as needs-human instead of completed. Merge conflicts and a checks timeout are recorded the same way but leave the job completed.

### Budget cap

A job is capped by money, not tokens: `PIZZA_DELIVERY_BUDGET_CAP_USD` (default 10; `off` disables it) is checked against the cost agents report. The token cap still applies to stages whose agent reports no cost. Usage is read only from Claude today; counting the other agents is planned. A stage that overruns but finished its work is kept; the job parks only if stages remain.

### Where data lives

Everything sits under one data directory (`PIZZA_DELIVERY_DATA_DIR`, else `$XDG_DATA_HOME/pizza-delivery`, else `~/.local/share/pizza-delivery`). Each kind can live elsewhere, set by an absolute path:

| Setting | Holds | Default |
| --- | --- | --- |
| `PIZZA_DELIVERY_LEDGER_DIR` | `ledger.sqlite3` | the data directory |
| `PIZZA_DELIVERY_ARTIFACTS_DIR` | job artifacts | `jobs/` |
| `PIZZA_DELIVERY_LOGS_DIR` | logs | `logs/` |
| `PIZZA_DELIVERY_METRICS_DIR` | metrics | `metrics/` |
| `PIZZA_DELIVERY_WORKTREES_DIR` | job worktrees | `worktrees/` |

A new location must exist, and no location may be, hold or lie inside another one (the data directory holding the ledger is the one exception). To move existing data, stop the daemon and run, for example, `pizza-delivery move artifacts /mnt/big/pizza-artifacts` (the parent directory must exist, the destination must be empty). The new place is remembered in `<data dir>/locations.json`, so no setting is needed; a setting that disagrees with it is an error. When autostart runs during a move, it reports that the data is in use. Retry once the move finishes.

A move is refused while a job holds a lease, while any process has its working directory or an open file in the data (checked through `/proc`, so on Linux), when the destination has too little room, or when the data holds a pipe, socket or device. It copies the data (holes in sparse files stay holes, absolute symlinks into the old place are pointed at the new one, the ledger goes through SQLite's backup), verifies the copy, and then switches `locations.json` in one step:

- Interrupted before the switch, the old place is still the one in use. Run the command again; it discards the half copy and starts over.
- Interrupted after it, the new place is in use and the daemon starts normally. What is left of the old copy is removed by running the command again. It is first renamed aside (`*.pizza-old-*`, or `ledger.sqlite3.moved-*`), and if anything in it differs from what was copied, it is kept and you are told where it is. Cleanup uses the move’s own records to identify temporary and old copies.

A moved location that is missing, unmounted or read-only is never recreated: the daemon does not start, and a running daemon holds all jobs, including started ones, until it is back.

The daemon warns below `PIZZA_DELIVERY_DISK_WARN_MB` free (default 5120) and starts no new job below `PIZZA_DELIVERY_DISK_STOP_MB` (default 1024); `0` turns a limit off. Jobs already started continue. The warning shows in `pizza-delivery status`, the web UI and the daemon log.

## Submitting

The `repo` of a submitted job is checked at submit time: an absolute path must be a git checkout, and a name is matched against known projects by name or path. An unknown name is rejected with the closest matches (`repository "ellians-master" was not found; did you mean ellians-masters?`).

Status: in use and under rework; planned behaviour is marked in [docs/philosophy.md](docs/philosophy.md). Start with [docs/designs/pizza-delivery.md](docs/designs/pizza-delivery.md) and [GLOSSARY.md](GLOSSARY.md).

Licensed under either of MIT ([LICENSE-MIT](LICENSE-MIT)) or Apache-2.0 ([LICENSE-APACHE](LICENSE-APACHE)) at your option.
