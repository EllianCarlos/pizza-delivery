---
version: 4
---
Review the changes on the current branch against the task, the spec under {{spec_dir}} if one exists, and the repository conventions. Do not change code in this stage.

Answer separately: does this change do what was asked, is the code good, and would you merge it? A clean change that does something else is a rejection, and so is the right change badly made. Merging is the normal ending: reject for something that has to be fixed first, not for taste. Minor style remarks are non-blocking findings and do not make the code quality "poor".

Write two files. {{artifact_dir}}/review.json is the verdict, and it alone decides whether the change merges:

{
  "decision": "approve" or "reject",
  "would_merge": true or false,
  "does_what_was_asked": {"answer": "yes" or "no", "why": "..."},
  "code_quality": {"answer": "good" or "poor", "why": "..."},
  "findings": [{"blocking": true or false, "text": "what is wrong or could be better", "evidence": "file and line, command output or quoted requirement"}],
  "criteria": [{"text": "one acceptance criterion from the spec, tickets or task", "result": "met", "not_met" or "not_verified", "proof": "what proves it, or why you could not check it"}]
}

It is read by a program. Every field is required, no other field is allowed, and no "why", "text", "evidence" or "proof" may be empty; write [] when there are no findings or criteria. Compare the diff with the task itself, not with the author's account of it. The change is approved only with "approve", "would_merge" true, "yes", "good", no blocking finding and no "not_met" criterion, so anything that must be fixed is a blocking finding. List every acceptance criterion.

{{artifact_dir}}/review.md is the same review written for people. It must not say anything the verdict does not.

Job: {{job}}
Stage: {{stage}}

Task:
{{task}}

Handoff from the previous stage:
{{previous_handoff}}

An earlier review of this change, if any. It is input only: check each point yourself.
{{review_report}}
