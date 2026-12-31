# Pizza Delivery glossary

**Job**: one submitted prompt and its whole run through the pipeline.

**Stage**: one pipeline step inside a job (for example disambiguate, spec, implement, review).

**Disambiguate**: the first stage of the full-feature and bug-fix plans; an investigate plan runs it after `investigate`. It resolves and verifies the repository, gathers context from memory, the repository and linked URLs or PRs, restates the task, and records every leftover ambiguity as an assumption. It never asks questions. Later stages inherit its assumption list and do not re-record identical assumptions.

**Handoff**: the validated document a finishing stage passes to the next stage.

**Feedback entry**: something the agent surfaces for the human: an assumption it made, a question it could not answer, or a risk it noticed.

**Confidence gate**: the pure rule that decides whether an assumption, open question or risk from a handoff reaches the inbox. Items below the inbox threshold (default 50) with high or irreversible impact go to the inbox; items at or above the auto threshold (default 80) are auto-resolved; the rest stay in the handoff. Missing or malformed confidence or impact metadata goes to the inbox. Budget-cap, unresolved-repo and sensitive diff feedback bypass the gate.

**Suppressed feedback**: a handoff item the confidence gate kept out of the inbox. It is recorded as a `feedback-suppressed` ledger event so nothing is dropped silently.

**Follow-up job**: a job created by the human replying to one or more feedback entries of an earlier job.

**Auto-merge**: the ship-time step that marks a job's PR ready and merges it with a merge commit once review passed (no blocking findings), the change leaves all owner-configured protected paths untouched, CI is green, the mergeable state is clean and any parent job's PR is already merged. The ledger records sensitive paths with the decision and includes the reason a PR stays open.

**Ledger**: the append-only log of everything that happened to every job.

**View**: one way of presenting the same set of jobs.

**Table**: the view that lists jobs as rows.

**Board**: the view that groups jobs into one column per job state.

**Pipeline**: the view that shows one lane per job with one segment per stage.

**Finished jobs**: in the web UI, jobs that are completed, failed or cancelled. A needs-human job is also terminal but stays visible. The Jobs page hides them by default; the "Show finished jobs" toggle or a job state filter that selects them shows them.

**Job state filter**: the multi-select in the Jobs page header that narrows every view (Table, Board, Pipeline) to the chosen states. Empty means no restriction, so visibility follows "Show finished jobs"; a non-empty filter wins over the toggle. Held in page state only, not persisted.

**Filter**: a set of property constraints that narrows a list of events, artifacts or feedback entries (the inbox). The inbox filter also covers an entry's status: open, answered or dismissed. Different properties are ANDed; repeated values of one property are ORed.

**Search**: a case-insensitive substring match over an item's text fields, ANDed with the filter.

**Insights**: deterministic patterns mined from the ledger (retry and failure causes by stage and agent, feedback dismissal rates, stage durations and cost, lease expiries per daemon run). A pattern at or above the threshold (default 3) can be filed as a `needs-triage` GitHub issue, only when the owner opts in with `--file-issues` or `PIZZA_DELIVERY_INSIGHTS_FILE_ISSUES`; an open issue for the same pattern is never duplicated and nothing is implemented or merged automatically.

**Suppression rule**: a per-repo rule learned from a dismissed feedback entry or one answered "no issue". The same kind and text in the same repo is kept out of the inbox (recorded as a `feedback-suppressed` event with decision `rule-suppressed`). The owner lists rules with `pizza-delivery suppressions` and removes one with `suppressions remove <id>`.

**Triage options**: the optional "Additional Parameters" a submitter can give with a job (template, report-only, max stages, context hint, extra risk flags) to override or sharpen what triage would decide from the prompt alone.
