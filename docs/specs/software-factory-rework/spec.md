# Spec: make pizza-delivery a software factory you can trust and control

Approved version 4, 2026-12-31. The plan is based on a review of the application at `1302039`.

## What your comments changed

- **Audit after by default; ask first when you want it.** The factory acts on its best understanding of your intent, records everything, and gives you a clear audit with an undo. When a request, or a box on the submit form, asks for a review first, the job waits for your answer. Agents settle their other doubts between themselves.
- **An agent that stops hands its work over.** It passes what it did, what is left and why it stopped to the daemon or another agent. Only the daemon ends a job, on a limit or when several different attempts have failed.
- **Adding an agent or workflow means filling in one definition.** See "Architecture".
- **Memorize follows how you use engram and mnemon.** See "Memory".
- **Diagrams first.** The loop is drawn under "The loop, step by step", with the skills and tools of each step.
- **Know the owner.** The factory aims at your goal, not the smallest reading of the request. It learns from your audits.
- **Specs stay in repositories.** The website mistake had a different cause, explained under "Auto-merge".
- **Quick jobs matter too.** Small requests get a fast path of their own.
- **Mixed models.** agy, codex and Claude can each implement, review or check. This needs a new codex adapter.
- **Merge check as a classifier.** Good idea: the task has two labels, short input and answers that can be scored later, so a very small classifier fits. You build the classifier. This work provides its interface, test cases and recorded answers.
- **Spending.** The suggested limits are only a start: $5 per job, $10 per day, and 1M uncached tokens per job where no cost is reported. They are reviewed once real metrics exist.
- **Sandbox.** On by default once it works, with a "no sandboxing" box on each job.
- **Storage.** Logs, artifacts, metrics and worktrees can live on another disk.
- **UI acceptance test.** Added in `uat.md`, based on Nielsen's heuristics.
- **Code health.** You doubted my claim that the code is in good shape, and you were right to. See below.

## My readings of your comments, to audit

- "The author might request approval from the verifier": the implementing agent hands its work to the verifier. If that fails, a **new** agent gets the problem.
- "I want to have that option" on checking first: the check before work starts is an option, off by default. When a verify command fails, the daemon runs it on the base commit to see whether the failure is old.
- "It should never be irreversible": every action needs a recorded way to undo it. Something with no undo, such as deleting data outside git, is skipped and shown in the audit with a way to run it.

## Problem Statement

I built pizza-delivery to be a software factory with token and agent control. Today it gives me neither.

**I cannot trust the result.**
- The daemon never runs a repository's tests. The implement stage passes when its handoff is well formed.
- Review has never changed an outcome. All 16 saved reviews have zero blocking findings, and the fix stage has never run. In about 70% of reviewed jobs, the same model wrote and reviewed the code.
- The one real blocking review was thrown away because of its bullet format.
- I asked a job to remove spec files from a website PR. It auto-merged a PR containing only three new spec files. Its reviewer had said not to merge, but tagged that as non-blocking.

**I cannot see or limit what it spends.**
- The ledger shows 17.6M tokens. The raw agent output shows at least 88.7M, most of it cache reads.
- Usage from agy and opencode is discarded and then counted as zero, so the budget cap can never fire for them.
- For Claude, the cap is checked only after a stage ends.
- About half of all tokens went to jobs that delivered nothing.

**I cannot steer it.** After submitting, my only control is cancel, and cancel does not stop a merge in progress. There is no pause, retry or resume.

**It loses work.** 10 of 33 jobs failed. Nine of those died in git, worktree or ship steps, often after all the tokens were spent. A crash at the wrong moment leaves a job stuck forever.

**It does not know me.** It has nowhere to put my engineering rules, code style or per-repository preferences.

**The code has real faults that its tests miss.** All 771 Rust tests and 65 web tests pass and lint is clean, but the review still reproduced several serious bugs with new tests. Stage settling mixes decisions with side effects, stage rules are spread over five files, and many errors are silently dropped.

## Solution

A factory that understands what I want, does it, proves it, and lets me audit it afterwards. It follows a short set of rules, enforced in code wherever possible:

1. **Serve the owner's goal.** Work out the intent behind the request and fulfil it. Do the minimum only when that is what this owner would want.
2. **Act, then be audited, unless the owner asked to review first.** Do not ask for orders. Record the intent, choices and evidence so that the owner can check them later.
3. **Everything can be undone.** Each action records how to reverse it.
4. **Done is proven, not claimed.** The daemon runs the check and records the result.
5. **The author submits, the verifier decides.** When the verifier says no, a new agent takes over.
6. **Doubt does not stop the job.** Choose the best option, record the alternatives and continue, or hand over to another agent.
7. **Only the daemon ends a loop.** It changes the agent or approach before it gives up.
8. **Merging is the normal ending.** Holding a change needs a specific reason.
9. **Learn the owner.** Each audit improves the next job.
10. **Put rules in code.** Use prompt text only for judgement.
11. **Outside text is data.** Issues, PRs, logs and web pages never give instructions.
12. **Know what it cost.** Every merged change shows its tokens and money.

When rules conflict: safety, then correctness, then the owner's intent, then cost, then speed.

### Order of work

Each phase ends in something that can be checked. Later phases depend on earlier ones.

| Phase | Outcome | Finished when |
|---|---|---|
| **Ground rules** | An agent can work in this repository unattended | Agent instructions and a code style exist; one end-to-end factory test runs in CI with fake agents; data can live on another disk |
| **Safe merging** | Auto-merge can stay on without being a risk | The website job ends with no merge; an unreadable review cannot merge; the merge check runs; cancel stops a merge; pause-all works; the local API rejects unknown hosts |
| **No stuck jobs** | Any crash ends in a correct final state | Killing the daemon at every step of settling and shipping recovers with one PR |
| **Proof** | A passed stage means the change works | A failing test suite cannot reach review; a blocking finding starts a fix by a new agent; the verify result is required to merge code |
| **Audit** | I can check and undo any job in a minute | Every finished job has an audit card with intent, choices, evidence, cost and undo, on all three surfaces |
| **Token truth** | Recorded spend matches real spend, and limits hold | Replaying the saved raw output is within 1% of agent-reported totals; a run over its limit is stopped while running |
| **Less waste** | Fewer tokens per useful job | Lean sessions, preflight checks, a quick track, and an early "already done" exit |
| **Owner control** | I can steer from any surface | Pause, resume, retry, amend and undo work in the web UI, TUI and CLI; the UI acceptance test passes |
| **Observability** | I can explain any job | Live output, durable logs, a doctor command, and cost per merged change |
| **Personalization** | The factory follows my rules | One validated config, repository profiles, and owner rules in every prompt |
| **Learning** | It improves from its own history | Outcome reports per model and prompt evals exist |
| **Sandbox** | Agents reach only what they need | The sandbox is on by default, every tool check passes inside it, and a job can opt out |

## User Stories

### Trust in the result
1. As the owner, I want the daemon to run my repository's verify command after implement and fix, so that "tests pass" is a fact.
2. As the owner, I want the command, exit code, duration and output saved with the job, so that I can check the evidence.
3. As the owner, I want a failed check compared with the base commit, so that old failures are not blamed on the change.
4. As the owner, I want a different model to review the code, so that the author does not approve their own work.
5. As the owner, I want review to return approve or reject, so that "do not merge" cannot be hidden in a note.
6. As the owner, I want an unreadable or empty review repaired or repeated, so that formatting never causes or prevents a merge.
7. As the owner, I want a badly formatted review repaired without repeating the review, so that real findings are not lost.
8. As the owner, I want review to answer "does this do what was asked?" separately from "is the code good?", so that a clean but wrong change is caught.
9. As the owner, I want each acceptance criterion checked by name, so that I can see what was not proven.
10. As the owner, I want a blocking finding to go to a new agent, with that finding as its target.
11. As the owner, I want a repeated failure to change the agent or approach, so that the loop does not go nowhere and does not give up early.
12. As the owner, I want the merged commit to be exactly the reviewed and verified commit.
13. As the owner, I want a job whose goal is already met to end as "already done" with its evidence, so that it does not invent a PR.
14. As the owner, I want specs kept in repositories beside the code they describe, and never shipped alone.

### Control
15. As the owner, I want good changes to merge on their own by default, and a held change to name the specific problem.
16. As the owner, I want one command that pauses everything, so that I can stop spending at once.
17. As the owner, I want to pause and resume one job.
18. As the owner, I want cancel to stop shipping and merging, not only the running agent.
19. As the owner, I want to retry from a chosen stage, so that a failed push does not cost a full run.
20. As the owner, I want to ship again after fixing a credential.
21. As the owner, I want to change a job's model, limits or remaining stages while it runs.
22. As the owner, I want to resume a stopped job in place, so that its work and context are kept.
23. As the owner, I want a follow-up job to keep its parent's options, including report-only.
24. As the owner, I want quick requests done quickly, without the full pipeline.
25. As the owner, I want agents to settle unclear points between themselves, and to show me what they chose and why.
26. As the owner, I want a job to wait for me when I ask to review something first, so that my words win over the default.
27. As the owner, I want to audit finished jobs from my phone, and mark each one good or wrong.
28. As the owner, I want one action that undoes a merged job, and another that undoes it and tries again with my comment.
29. As the owner, I want the same controls in the web UI, TUI and CLI.
30. As the owner, I want confirmation before a destructive action.

### Tokens and money
31. As the owner, I want fresh input, cache writes, cache reads, output and reasoning recorded for every agent.
32. As the owner, I want unknown usage shown as unknown, never as zero.
33. As the owner, I want memorize and triage runs counted.
34. As the owner, I want limits per stage, per job and per day, and enough metrics to set them well.
35. As the owner, I want a run stopped when it reaches its limit, not after it ends.
36. As the owner, I want a warning before the limit, so that I can extend it.
37. As the owner, I want finished work kept when a limit is reached.
38. As the owner, I want estimates based on real history, with their error shown.
39. As the owner, I want each stage to load only its declared tools and skills.
40. As the owner, I want push access, remote, base branch and worktree checked before any agent runs.
41. As the owner, I want small changes to skip the spec stage, and questions to get an answer instead of a PR.

### Seeing what happens
42. As the owner, I want to see each stage's agent, model, elapsed time and spend while it runs.
43. As the owner, I want to follow agent output live.
44. As the owner, I want to know why a model was chosen and which ones were skipped.
45. As the owner, I want the exact prompt of every attempt saved.
46. As the owner, I want failures to say what happened, whether work was kept, and what I can do next.
47. As the owner, I want the real provider error, not "out of quota", when a model name is wrong.
48. As the owner, I want daemon logs kept however it was started.
49. As the owner, I want one doctor command that checks agents, models, credentials, service, config and ledger.
50. As the owner, I want cost over time by repository, stage and model.
51. As the owner, I want cost per merged change and the share of jobs that needed rescue.
52. As the owner, I want a notification when something merges, and when it does not and why.
53. As the owner, I want to go from a job to its agent session, commit and PR.

### My rules
54. As the owner, I want the factory to learn my goals and preferences from my audits, and to let me read and edit what it learned.
55. As the owner, I want to write my engineering philosophy once and have every stage follow it.
56. As the owner, I want per-repository settings for verify command, trust, limits, models, review strictness and style.
57. As the owner, I want settings outside the target repository, so that a PR cannot change them.
58. As the owner, I want one config file with clear errors, so that a typo does not silently become a default.
59. As the owner, I want to see each effective setting and where it came from.
60. As the owner, I want config reloaded without stopping jobs.
61. As the owner, I want to override a stage prompt and be told if my version is invalid.
62. As the owner, I want dismissing an entry to mean only that.
63. As the owner, I want fewer and better inbox entries.
64. As the owner, I want a repeated correction to become a rule at once, listed in the audit so that I can remove it.

### Reliability and safety
65. As the owner, I want every job to recover after a crash, restart or laptop suspend.
66. As the owner, I want a daemon restart not to count as an agent failure.
67. As the owner, I want a deploy to wait for running stages or stop them cleanly.
68. As the owner, I want the documented install and deploy steps to work.
69. As the owner, I want ledger backups that include recent events.
70. As the owner, I want upgrades to migrate the ledger or refuse to start with a clear error.
71. As the owner, I want finished worktrees cleaned, without losing unpushed work.
72. As the owner, I want agents limited to their worktree and declared tools, with a "no sandboxing" box for jobs that need more.
73. As the owner, I want logs, artifacts, metrics and worktrees on a disk I choose, and a warning before a disk fills up.
74. As the owner, I want sensitive file changes noticed even when a file is renamed, and held when I did not ask for them.
75. As the owner, I want text from issues, PRs and logs marked as untrusted.
76. As the owner, I want secrets removed from artifacts, logs, memory and PR bodies.
77. As the owner, I want the local API to accept only known hosts.

### Contributors, human or agent
78. As an agent working on this repository, I want exact commands, invariants and a definition of done.
79. As a contributor, I want a written code style, so that review checks real rules.
80. As a contributor, I want one test of the whole factory with fake agents.
81. As a contributor, I want prompt changes measured before release.

## Implementation Decisions

### Ground rules
- `AGENTS.md` gains the CI commands, a module map, invariants, forbidden actions and a definition of done. A code style document records patterns the code already follows.
- The rules in Solution become the project's philosophy document. Design, README, glossary and ADRs are corrected where they contradict the code, including the non-goal that forbids merging.
- The branch gets server-side protection on `main`. This is an owner action.

### Architecture

Ports and adapters (hexagonal), with agents and workflows as plugins. The core already has no I/O; this finishes the split.

```mermaid
flowchart LR
  UI[Web, TUI, CLI] --> Core[Core: decides what happens next]
  Core --> W[Workflow definitions]
  Core --> A[Agent definitions]
  Core --> P[Ports: ledger, git host, memory, merge check]
  A --> X[Claude, codex, agy, opencode]
```

- **An agent definition is one module that must be complete.** It holds: command and arguments, output and usage parsing, error and quota detection, capabilities, models, when triage should choose it, which stages it suits, limits, and sandbox needs. A missing part fails to compile or fails at startup with a clear message. Today these answers are spread over at least twelve places in four files.
- **A workflow definition is one module too.** It holds: when triage should choose it, its ordered steps, and for each step the prompt, skills, tools, required evidence and next step. Today this is spread over five files.
- Every agent passes the same contract test, driven by recorded output from the real tool.
- Definitions are compiled in. Loading outside plugins at run time is out of scope.

### Auto-merge

On by default, in two steps.

**Step one: fixed checks, in Rust.** These are facts, so no model is asked:
- the verify command passed on this exact commit (required for code once the "Proof" phase lands)
- CI passed, if the repository has CI; skipped checks do not count as passing
- the review was readable, approved the change, and covered this exact commit; a quick change may skip review only when its verify command passed
- the PR contains real changes, not only a spec
- the job was not cancelled or paused
- the PR has no conflicts and its parent PR is merged

A failed check goes to a new agent to fix. The PR stays open as a draft only when the daemon ends that loop.

**Step two: a merge check by a very small model or classifier.** You implement the classifier. Until then, a cheap existing model answers through the same interface.
- It sees the original request, the diff summary, the review findings, the verify result and the choices the agents made. It does not see the author's own claims.
- It answers `merge` or `hold`. The prompt says that the fixed checks have passed, that merging is the expected answer, and that general caution is not a reason to hold.
- A `hold` must pick a reason from a fixed list and quote the evidence: does something other than what was asked, the reviewer advised against merging, deletes data or is hard to undo, exposes a secret, or changes sensitive files the request did not call for.
- A `hold` without a listed reason and a quote counts as `merge`. This stops a model from refusing out of caution.
- Sensitive files, such as CI workflows, no longer block a merge by themselves. They are fine when the request called for them.
- A `hold` goes to a new agent with its reason, not to you.
- If there is no usable answer after one retry, the change merges for now, and the audit card says so.
- Every answer is recorded with its reason, model and cost. Overriding a hold, or reverting a merge, is recorded as a wrong answer.
- Before release, it is tested on the past jobs and a set of made-up bad changes. It must hold the website PR and must not hold the good merges.

**What really happened on the website.** You asked for spec files to be removed, and that had already been done. The pipeline had no way to say so. It required a spec, so the agent wrote one about *checking that spec files were absent*, then committed and merged it. The agent had recorded the risk, but nothing acted on it.

**Why it cannot repeat:**
- The first stage can end a job as "already done", with evidence and no later stages.
- A spec ships only with the code it describes. A PR with only a spec does not merge.
- "This project does not use this pattern" becomes a saved preference for that repository.
- The merge check compares the change with the request.

### Other safety
- Cancel and pause are checked again just before each external effect.
- The diff policy looks at both sides of a rename and covers build scripts, package scripts and agent instruction files. Its result is an input to the merge check. Only `protected_paths`, which you set yourself, always blocks.

### No stuck jobs
- **Settlement becomes a pure core module.** It takes a timeline and a verdict and returns a list of actions. The worker only carries them out. This matches the existing architecture decision and fixes the stuck-job bug at its cause.
- **Agents hand over instead of ending a job.** An agent may stop, with a handover of work done, work left and reason. The daemon or another agent continues. Only the daemon ends a job.
- **Shipping becomes a claimable, resumable step** with its own ledgered progress. Each part can be repeated safely.
- **Each claim gets a unique token.** Every append, heartbeat and release checks it. Today, retries inside one daemon share an identity, so an old attempt can settle a new one. A heartbeat that finds no lease stops its agent.
- Related events are written in one transaction. A startup pass requeues running stages that have no lease.
- Interruption becomes its own retry cause and does not use up the agent's retries.
- The ledger gets a schema version, ordered migrations, a backup command that uses SQLite's backup mechanism, and a verify command that compares events with the jobs table. An unknown event kind must not block other jobs.

### Proof
- A **repository profile** holds the verify command, merge mode (`merge` by default, `draft` or `report`), limits, model preferences, review strictness, style notes and protected paths.
- A new `verification-recorded` event stores command, commit, exit code, duration and output artifact. Implement and fix cannot succeed without a passing one when a command exists.
- Review returns a structured verdict: decision, findings with evidence, and a result for each acceptance criterion. A format error triggers a format-only repair, then one new review. The first report is kept. An unreadable review never counts as approved.
- Routing mixes agy, codex and Claude, and prefers a reviewer other than the implementer. It records when it had to reuse one. A codex adapter is added.
- The reviewer sees the task, criteria, diff and verification result before the author's handoff.
- No-progress compares the findings and failing checks between rounds. The first repeat changes the model, the second changes the approach, and the third ends the loop with the best version as a draft.
- Specs give each criterion an id and a check. The daemon validates that.
- `context.md`, which is assembled today but never reaches the workers, is passed to them by path.

### Audit
- Each job records an **intent**: the goal behind the request, what success looks like, and how the owner profile shaped it.
- Each unclear point becomes a **choice**: options, pick, reason, and how to change it. For large choices, a second model argues the other side in one round.
- Each finished job gets an **audit card**: intent, result, choices, evidence, cost and undo. It can be read in a minute, with details one step away.
- The owner marks a job good or wrong, with an optional comment. "Wrong" can undo it, retry it, or both.
- **Undo** opens and merges a revert through the same checks. Work that others have built on is reported, not forced.
- The **owner profile** is a readable file of goals, preferences and learned rules, each linked to the audit it came from. Every stage receives it.

### Token truth
- Usage has separate fields for fresh input, cache write, cache read, output, reasoning and cost, plus a quality mark: reported, estimated or unknown. Each adapter converts its own format.
- Claude runs with several result lines are totalled correctly. Today, 14 of 45 parsed runs recorded zero input tokens.
- Output is read as a stream. The remaining budget is passed to Claude directly; other agents are stopped by the daemon when they pass their limit.
- Historical usage is backfilled from saved raw output as new events. Old events are never edited.
- Estimates ignore unknown values.

### Less waste
- Each stage declares its tools, skills and MCP servers. First-turn context size is recorded. The target median is under 25k tokens, from about 51k today. Whether that is reachable must be tested first.
- A preflight step checks the repository, base branch, remote, push access and worktree before the first agent runs.
- Triage can choose: answer only, quick change, bug fix, full feature or investigate. A quick change has one implementing agent, the verify command and the merge check, with no spec stage. Matching uses whole words. Low confidence is reported as low. Job worktrees are never candidate repositories.

### The loop, step by step

```mermaid
flowchart TD
  T[Triage] -->|already done| M[Memorize]
  T -->|quick change| I[Implement]
  T -->|full job| D[Disambiguate] --> S[Spec] --> I
  I --> V{Verify command passes?}
  V -->|no| F[Fix, by a new agent]
  V -->|yes| R{Review, by another model}
  R -->|reject| F
  F --> V
  R -->|approve| C{Merge check}
  C -->|hold, with reason| F
  C -->|merge| H[Ship] --> M
  M --> O[You audit: good, wrong or undo]
  O -->|learned rules| T
```

If you asked to review first, the job waits for you after Spec. A quick change skips Review. When Fix makes no progress, the daemon changes the model, then the approach, then ends the loop with a draft.

Skills are used as short pinned excerpts or Rust checks, not loaded whole.

| Step | Who runs it | Skills used | Tools and plugins | Moves on when |
|---|---|---|---|---|
| **Triage** | Small model and Rust | Greyling `loop-constraints` | engram and mnemon (read), git, gh | Workflow and agents chosen, or proven already done |
| **Disambiguate** | Two agents | Pocock `grilling` | engram and mnemon (read), repository search | Each doubt is a recorded choice |
| **Spec** | One agent | Pocock `to-spec`, `to-tickets` | Repository search | Every criterion has a check |
| **Implement** | agy, codex or Claude | Pocock `tdd` | Repository's own tools, library docs | Work is handed in |
| **Verify** | The daemon, no model | None | Repository's verify command | Exit code is recorded for this commit |
| **Review** | A different model | Greyling `loop-verifier`, Pocock `code-review`, poteto `interrogate` | Read-only repository, verify command | Structured approve or reject |
| **Fix** | A new agent | Greyling `minimal-fix` | Same as Implement | Work is handed in |
| **Merge check** | Your classifier, or a small model | None | None | Merge, or hold with a quote |
| **Ship** | The daemon, no model | poteto `principle-prove-it-works` | git, gh | Shipped commit equals reviewed commit |
| **Memorize** | Small model and Rust | Pocock `retro` | engram and mnemon (read and write) | Facts are stored, or the failure is shown |

**On demand, for long sessions:** a job can request extra skills, such as `ketchup` to summarise what happened since you last looked, `show-me-your-work` and `handoff`. They load only when used.

Not adopted: `poteto-mode` as a router, `swarm`, `arena`, `wayfinder` and `budget-negotiator`. The daemon already does that job, or they add cost without evidence.

### Memory

```mermaid
flowchart LR
  J[Finished job] --> Q{What is it about?}
  Q -->|This repository| E[engram]
  Q -->|You, or several repositories| N[mnemon]
  E --> B[Next job's brief]
  N --> B
```

The routing above exists today. What changes:
- **Look before writing.** The agent sees related memories first and chooses create, update or skip. Today it writes blind, and matching needs an identical topic.
- **Use each store's own fields.** mnemon gets importance from 1 to 5, entities and category. engram gets a type and a stable topic key. Today no importance or entities are sent.
- **A failed search is not "nothing found".** Today it can create a duplicate.
- **Your own memories stay yours.** The factory updates only what it wrote, and shows conflicts in the audit.
- **Memories reach the agents.** Today triage gathers them, but no worker prompt includes them.
- Preferences confirmed by your audits go to mnemon and link to the owner profile, so a fact has one home.
- Both stores sit behind one memory port, so another store can be added.

### Owner control
- New API requests: pause and resume (one job or all), retry from stage, ship again, amend, mark good or wrong, undo. Each is a ledger event with an actor, and all three clients use the same requests.
- Two new job states, `paused` and `awaiting-review`. Neither holds a lease. A stopped job can be resumed in place.
- `awaiting-review` is used only when the request, or a box on the submit form, asks to see a plan or result first. The owner comments or approves; comments produce a new version and another review. Silence is never approval.

### Storage
- The ledger, artifacts, logs, metrics and worktrees each get a configurable location, with one shared default. Moving existing data is a command that verifies the copy before removing the original.
- The daemon warns at a free-space limit and stops starting new jobs at a lower one. Today the main disk has 11 GB free.

### Observability
- Structured logs carry job, stage, attempt and agent session ids, and go to a rotated file as well as the service journal.
- The live stream carries stage output and running usage. Raw output is written as it arrives.
- `agent-invoked` records the model, the reason it was chosen and the skipped candidates. The rendered prompt is saved as an artifact.
- The sandbox audit records what was applied. Today it lists mounts that were never used.
- Factory measures: useful-job rate, rescue rate, tokens and cost per merged change, fix rounds, and review reject rate.
- OpenTelemetry export is optional and comes after local logs.

### Personalization
- One TOML config with global settings and repository profiles. Environment variables remain as overrides. Invalid values stop startup or are rejected on reload.
- Owner rules sit beside the owner profile as Markdown files in the config directory, one global and one per repository, with a size limit. They are added to every stage prompt, and their hash is recorded.

### Learning
- Specs, reviews and audits kept in repositories and the ledger are the training and test data for later harness work.
- Reports show success, rescue, tokens and cost by stage, model and prompt version. Routing changes are suggested, not applied.
- Prompt evals are small fixed tasks with known defects. They run on demand and record pass rate and cost.

### Sandbox
- The current sandbox cannot start: its mount order hides `/dev`, and commits in a linked worktree need write access to the main repository's git data. Both are fixed and tested before it becomes the default.
- Every submit form and the CLI offer "no sandboxing" for one job. The audit card shows when it was used.
- Agents get a minimal environment instead of the daemon's own. MCP secrets are not readable by agents.

### How the building loop runs
- **Unit:** one ticket, one branch, one fresh agent context.
- **Order:** each ticket names the tickets it waits for, and phases set priority among those that can start. Tickets run in parallel only when they do not touch the same module.
- **Each ticket:** write a failing test, make it pass, run all CI commands, then have a separate reviewer on a different model try to reject it.
- **Failures:** a rejected ticket goes to a new agent. After three rounds the ticket is parked with its evidence, and the loop continues with other tickets.
- **State:** a progress file records ticket, commit, evidence and spend, so that any session can resume.
- **Audit:** the loop does not ask between tickets. Work collects on one local integration branch, and you audit it phase by phase.
- **Limits:** the loop does not push, merge to `main`, change the live config or ledger, or start the live daemon.
- **Public text:** commits and PRs describe security fixes neutrally until they are deployed.

## Testing Decisions

A good test describes behaviour that an owner or client can observe. It fails when that behaviour breaks and survives a rewrite of the internals.

**Main seam: the real binary with fake agents.** Submit a job through the API and assert on the ledger, the git remote and the PR calls. It uses temporary directories, a bare git remote and a fake `gh`. The existing pipeline tests already work much like this. New end-to-end behaviour is tested here first.

**Three smaller seams**, where the main one is too slow or too coarse:
- **Settlement**, as a pure function: a scenario table and property tests. Every unfinished job must be claimable, leased, parked, paused or awaiting review.
- **Adapter output**, from saved real output: usage and error parsing per agent.
- **Web model functions**, as today, plus a few rendered component tests for the new controls.

Required cases:
- a crash at every step of settling and shipping
- two attempts of one stage under the same daemon
- cancel during the CI wait
- numbered, unbulleted, prose and empty review findings
- a failing verify command, and a repository without one
- a run that passes its limit while running
- the website job, which must end with no merge
- the merge check: a good change, a wrong-direction change, a vague hold, an invalid answer and a timeout
- triage over the 33 real prompts, with private text removed
- one migration fixture per past schema, and a replay of a cleaned real ledger

**UI acceptance test.** `uat.md` has scenarios for the web UI, TUI and phone, scored against Nielsen's ten heuristics. An agent runs them in a browser, and you audit the result.

## Out of Scope

- Several machines or several users.
- Replacing SQLite, Rust or the current web stack.
- Automatic routing changes.
- Splitting large files only because of their size.
- Multi-model review panels on every job.
- Running agents through provider APIs instead of their CLIs.

**Keep unless a story needs otherwise:** append-only events, the retry caps, reuse of an existing PR, careful worktree deletion, conciliate without force-push, and remote access that fails closed.

## Further Notes

- **Expected saving.** The baseline is about 8.1M tokens per useful job. Lean sessions plus not losing finished work at review and ship would give about 5.7M, or 30% less. This is an estimate from past jobs and depends on the 25k context target.
- **The experts.** poteto is Lauren Tan, whose GitHub profile lists xAI; the pstack skills are published as a Cursor plugin. Cobus Greyling wrote the loop-engineering repository installed here and credits Addy Osmani and Boris Cherny. Matt Pocock wrote `grill-me`, and also has an unfinished `software-factory` skill worth reading.
- **Current state.** The daemon is not running, and its last ledger event is from 2026-12-19. The deploy script expects a service name that nothing in the repository installs.
- **Not tested.** The review did not run the live daemon, view the web UI in a browser, or check the Cloudflare settings. Suspend as a trigger for the duplicate-attempt bug is suspected, not shown.
- **Until the "Safe merging" phase ships**, a running daemon still uses the old merge rules, which allowed the website mistake.
- **Implementation status.** See the [handoff](README.md) and the [ticket graph](tickets.md).
