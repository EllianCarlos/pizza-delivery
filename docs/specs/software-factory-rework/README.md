# Software factory rework handoff

The version 4 [spec](spec.md) is approved. The [ticket graph](tickets.md) holds all 46 tickets and their dependencies. [UI acceptance](uat.md) documents the final operator scenarios.

Integration is on `factory-rework` at `9fd8ff7`, based on `1302039`. Six tickets are merged. The last integration run passed formatting, Clippy, and the Rust suite, including the factory test. The factory test also passed 200 repeated runs. The integration branch has no release or deployment.

## Saved branches

| Ticket | Branch and tip | Resume here |
| --- | --- | --- |
| [Cancel stops work](tickets/cancel-stops-work.md) | `factory-rework-cancel-stops-work` at `ffbe332` | Round 2 in progress. Finish the state transition and active triage cancellation checks, process lifecycle safeguards, and factory coverage. Preserve accounting for work that had already run. Run full CI, then request independent verification. |
| [Diff facts](tickets/diff-facts.md) | `factory-rework-diff-facts` at `2ffdc11` | Round 1 rejected. Extend the build and agent-instruction path coverage to include active repository entry points. Define repository-root protected path semantics and add acceptance tests. |
| [Real usage](tickets/real-usage.md) | `factory-rework-real-usage` at `2b6544f` | Round 3 ready for independent verification. Confirm reported, estimated, and unknown usage across rollups and displays. Verify active, failed-launch, and late-cancellation scenarios, and replay append-only backfill against isolated fixtures. |
| [Storage location](tickets/storage-location.md) | `factory-rework-storage-location` at `cbae34f` | Parked after three rejected verification rounds. Reopen once temporary registry files can be created and cleaned up with explicit ownership, and a regression proves that existing data is preserved. |

## Evidence at the checkpoint

- Cancellation added two daemon regressions for an active CI check and cancellation before push launch. Both failed before the repairs. Six cancellation integration tests passed before the final audit compatibility adjustment. Formatting and diff checks passed at the final tip. Full verification remains due.
- Diff facts records both rename paths and includes them in merge decisions. Owner-protected paths hold a merge while other sensitive paths can proceed. Independent verification passed all 823 Rust tests, 65 web tests, generated types, and native Nix checks. The remaining coverage issue includes `web/build.ts`, `scripts/vendor-web.sh`, `nix/package.nix`, and repository `SKILL.md` files.
- Real usage passed 846 Rust tests, formatting, Clippy, generated types, web typecheck, all 69 web tests, and the web build. Native Nix package build passed at `7e704d4`. The final flake check was interrupted and is pending.
- Storage verified alternate locations, shutdown and retry recovery, startup locking, and the targeted storage CLI suite. Formatting, Clippy, web checks, and native Nix checks passed. Round 3 still failed the preservation check for a pre-existing registry temporary file. A concurrent web build also coincided with an HTTP compression test failure. Run the web build before rerunning the Rust workspace suite and standalone core and generated-type checks.

Current integration contains agent definitions (`eda745d`), agent instructions (`41837c1`), host validation (`5cbe752`), strict review verdicts (`a3aeb85`), claim token fencing (`4dda5ff`), and the end-to-end factory test (`9fd8ff7`). Safety work remains open.

## Continue from Git

1. Fetch all branches. Read the spec and the current ticket before starting. Use a fresh worktree per ticket, starting from its saved branch when one exists, otherwise from `factory-rework`.
2. Resume independent verification of Real usage and the Cancellation repair. Then repair Diff facts. Work ready in parallel includes Already done, Checked criteria, Codex agent, Interruptions are not failures, Ledger safety, Memory stores, Preflight, and Pure settlement. Avoid concurrent work on the same modules.
3. Before requesting verification, incorporate the current integration tip and run the checks in `.github/workflows/ci.yml`. Build web assets before running Rust integration tests that serve them. Use temporary data, repositories, and sockets for tests.
4. After independent verification passes, merge the ticket branch into `factory-rework`, run CI there, and record the merge in the ticket graph. Start newly unblocked work from that tip. Keep the handoff and ticket docs on `factory-rework-handoff` while the implementation advances on `factory-rework`.
