---
version: 2
---
The review below could not be read because it does not follow the required format. Rewrite it in that format. Do not review again, do not change code, and do not add, drop, soften or re-rank anything it says. If it says the change must not be merged, the decision is "reject", "would_merge" is false and that is a blocking finding.

Write the verdict to {{artifact_dir}}/review.json:

{
  "decision": "approve" or "reject",
  "would_merge": true or false,
  "does_what_was_asked": {"answer": "yes" or "no", "why": "..."},
  "code_quality": {"answer": "good" or "poor", "why": "..."},
  "findings": [{"blocking": true or false, "text": "...", "evidence": "..."}],
  "criteria": [{"text": "...", "result": "met", "not_met" or "not_verified", "proof": "..."}]
}

Every field is required, no other field is allowed, and no "why", "text", "evidence" or "proof" may be empty. Take every answer from the review. If it gives no answer to one of them, leave that field out rather than guess. Where it gives no evidence or proof, write "none given".

Copy the review's own words into {{artifact_dir}}/review.md.

Job: {{job}}
Stage: {{stage}}

Review to rewrite:
{{review_report}}
