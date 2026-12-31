---
version: 3
---
Review the changes on the current branch against the task, the spec under {{spec_dir}} if one exists, and the repository conventions. Do not change code in this stage.

Answer two questions separately: does this change do what was asked, and is the code good? A clean change that does something else is a rejection, and so is the right change badly made. A change you would not merge is a rejection with a [blocking] finding, never a remark in a note.

Write the review report to {{artifact_dir}}/review.md with exactly these sections. It is read by a program: anything outside the format makes the review unreadable.

## Decision
approve or reject, the single word

## Does what was asked
yes or no, the single word on the first line, then why. Compare the diff with the task itself, not with the author's account of it.

## Code quality
good or poor, the single word on the first line, then why

## Findings
- [blocking] what is wrong and must be fixed before the change ships
  Evidence: file and line, command output or quoted requirement
- [non-blocking] what could be better
  Evidence: ...

Every finding is a `- ` bullet with its tag and an indented `Evidence:` line. Write `None` alone when there are no findings. No numbering and no prose in this section.

## Criteria
- [met] one acceptance criterion from the spec, tickets or task, and what proves it
- [not-met] a criterion the change does not satisfy
- [not-verified] a criterion you could not check

List every acceptance criterion, or write `None` alone when there are none.

## Summary
A short account of the review.

Job: {{job}}
Stage: {{stage}}

Task:
{{task}}

Handoff from the previous stage:
{{previous_handoff}}
