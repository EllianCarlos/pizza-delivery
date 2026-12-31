# UI acceptance test, after Nielsen's ten usability heuristics

Run by an agent in a real browser at desktop and phone width, against an isolated daemon with fake agents and seeded jobs. The owner audits the result. The TUI repeats the scenarios marked (TUI).

## Setup
Seed one job in each situation: running, queued, paused, waiting for quota, completed and merged, held, failed at ship, already done, and over its limit. Include one job with unknown usage, one with an unclear choice, and one run without a sandbox.

## Scenarios

| Heuristic | Scenario | Pass when |
|---|---|---|
| Visibility of system status | Open the app while a stage runs (TUI) | Stage, agent, model, elapsed time and spend are visible within 5 seconds and change without a reload. A lost connection is shown. |
| Match with the real world | Read the failed and waiting jobs (TUI) | Each message says what happened, whether work was kept and what comes next. No raw command output comes first, and words match the glossary. |
| User control and freedom | Pause, resume, retry from a stage, and undo a merged job (TUI) | Each takes at most three actions from the job list, and its result is shown. Undo is offered on every merged job. |
| Consistency and standards | Do the same action in the web UI, TUI and CLI | Names, states and results are the same on all three. |
| Error prevention | Submit with an unknown model, a bad limit and an empty prompt; cancel a running job | Bad values are caught before submitting. Cancel asks first and says what is kept. |
| Recognition over recall | Submit a job for a known repository | Repository, model and limits come from lists or defaults. No identifier must be typed. |
| Flexibility and efficiency | Submit a quick job; audit five jobs with the keyboard | A quick job needs only a prompt. Five audits need no mouse. |
| Aesthetic and minimalist design | Open an audit card on a phone | Intent, result, cost and undo fit on the first screen. Details are one step away. No sideways scrolling. |
| Recover from errors | Fix the job that failed at ship | The page offers "ship again", and earlier stages do not run again. |
| Help and documentation | Find out why a model was chosen, and what "held" means | Both are answered on the page. |

## Accessibility
Every scenario also works by keyboard only. Controls have names for screen readers, contrast meets WCAG AA, and status never relies on colour alone.

## Scoring
Rate each problem from 0 (none) to 4 (must fix), with a screenshot and steps. The test passes with every scenario completed and nothing rated 3 or 4.
