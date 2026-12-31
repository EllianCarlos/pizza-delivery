---
version: 1
---
The review report below could not be read because it does not follow the required format. Rewrite the report in that format. Do not review again, do not change code, and do not add, drop, soften or re-rank anything it says. If it says the change must not be merged, the decision is reject and that is a [blocking] finding.

Write the rewritten report to {{artifact_dir}}/review.md with exactly these sections:

## Decision
approve or reject, the single word

## Does what was asked
yes or no, the single word on the first line, then the report's reason

## Code quality
good or poor, the single word on the first line, then the report's reason

Take both answers from the report. If it gives no answer to one of them, leave that section out rather than guess.

## Findings
- [blocking] or [non-blocking] followed by the finding
  Evidence: the evidence the report gives, or "none given"

Every finding is a `- ` bullet with its tag and an indented `Evidence:` line. Write `None` alone when the report has no findings.

## Criteria
- [met], [not-met] or [not-verified] followed by each acceptance criterion the report judges

Write `None` alone when the report judges no criteria.

## Summary
The report's own summary.

Job: {{job}}
Stage: {{stage}}

Report to rewrite:
{{review_report}}
