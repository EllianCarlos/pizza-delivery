use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

use crate::handoff::sections;
use crate::triage::Feedback;

pub const MAX_FIX_ROUNDS: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReviewError {
    #[error("review.json is not a readable verdict: {0}")]
    Unreadable(String),
    #[error("review report has no 'Findings' section")]
    MissingFindings,
    #[error("the 'Findings' section holds neither a tagged finding nor None")]
    EmptyFindings,
    #[error("finding is not classified as [blocking] or [non-blocking]: {0}")]
    Unclassified(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub blocking: bool,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    Approve,
    Reject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum YesNo {
    Yes,
    No,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GoodPoor {
    Good,
    Poor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Met,
    NotMet,
    NotVerified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    pub answer: YesNo,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quality {
    pub answer: GoodPoor,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reported {
    pub blocking: bool,
    pub text: String,
    pub evidence: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Criterion {
    pub text: String,
    pub result: Outcome,
    pub proof: String,
}

/// The reviewer's `review.json`. It alone decides whether a change merges; the
/// report beside it is for people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verdict {
    pub decision: Choice,
    pub would_merge: bool,
    pub does_what_was_asked: Asked,
    pub code_quality: Quality,
    pub findings: Vec<Reported>,
    pub criteria: Vec<Criterion>,
}

impl Verdict {
    pub fn read(text: &str) -> Result<Self, ReviewError> {
        let unreadable = |why: &str| ReviewError::Unreadable(why.to_owned());
        let typed: Self = serde_json::from_str(text).map_err(|e| unreadable(&e.to_string()))?;
        // The derived reader also takes arrays for objects and maps for words;
        // only the documented shape survives a round trip unchanged.
        let raw: Value = serde_json::from_str(text).map_err(|e| unreadable(&e.to_string()))?;
        if serde_json::to_value(&typed).ok() != Some(raw) {
            return Err(unreadable("a field has the wrong type"));
        }
        let mut required = vec![&typed.does_what_was_asked.why, &typed.code_quality.why];
        required.extend(typed.findings.iter().flat_map(|f| [&f.text, &f.evidence]));
        required.extend(typed.criteria.iter().flat_map(|c| [&c.text, &c.proof]));
        if required.iter().any(|s| s.trim().is_empty()) {
            return Err(unreadable("a reason, finding, evidence or proof is empty"));
        }
        Ok(typed)
    }

    /// The reported findings plus one blocking finding per other reason the
    /// verdict is not an approval.
    pub fn findings(&self) -> Vec<Finding> {
        let mut findings: Vec<Finding> = self
            .findings
            .iter()
            .map(|f| Finding {
                blocking: f.blocking,
                text: f.text.clone(),
            })
            .collect();
        let asked = &self.does_what_was_asked;
        let quality = &self.code_quality;
        if asked.answer == YesNo::No {
            findings.push(held(format!("does not do what was asked: {}", asked.why)));
        }
        if quality.answer == GoodPoor::Poor {
            findings.push(held(format!("code quality is poor: {}", quality.why)));
        }
        for c in self.criteria.iter().filter(|c| c.result == Outcome::NotMet) {
            findings.push(held(format!(
                "acceptance criterion not met: {} ({})",
                c.text, c.proof
            )));
        }
        let said_no = match (self.decision, self.would_merge) {
            (Choice::Reject, _) => Some("the review decided reject"),
            (Choice::Approve, false) => Some("the reviewer would not merge this change"),
            (Choice::Approve, true) => None,
        };
        if let Some(said_no) = said_no {
            if blocking(&findings).is_empty() {
                let mut reasons = vec![asked.why.clone(), quality.why.clone()];
                reasons.extend(self.findings.iter().map(|f| f.text.clone()));
                findings.push(held(format!("{said_no}; it wrote: {}", reasons.join("; "))));
            }
        }
        findings
    }

    pub fn approves(&self) -> bool {
        blocking(&self.findings()).is_empty()
    }

    pub fn unverified(&self) -> Vec<String> {
        self.criteria
            .iter()
            .filter(|c| c.result == Outcome::NotVerified)
            .map(|c| format!("{} ({})", c.text, c.proof))
            .collect()
    }

    /// What the fix stage is given.
    pub fn render(&self) -> String {
        let outcome = if self.approves() {
            "approved"
        } else {
            "rejected"
        };
        let mut out = format!("Review verdict: {outcome}\n\nReasons it is not approved:\n");
        let findings = self.findings();
        for f in blocking(&findings) {
            out.push_str(&format!("- [blocking] {}\n", f.text));
        }
        out.push_str("\nFindings:\n");
        for f in &self.findings {
            let tag = if f.blocking {
                "blocking"
            } else {
                "non-blocking"
            };
            out.push_str(&format!(
                "- [{tag}] {}\n  Evidence: {}\n",
                f.text, f.evidence
            ));
        }
        out.push_str("\nAcceptance criteria:\n");
        for c in &self.criteria {
            let result = match c.result {
                Outcome::Met => "met",
                Outcome::NotMet => "not met",
                Outcome::NotVerified => "not verified",
            };
            out.push_str(&format!("- [{result}] {}\n  Proof: {}\n", c.text, c.proof));
        }
        out
    }
}

fn held(text: String) -> Finding {
    Finding {
        blocking: true,
        text,
    }
}

/// Whether an unreadable report is whole enough to be rewritten in the right
/// format. An empty or cut-off one is reviewed again instead.
pub fn repairable(original: &str) -> bool {
    let text = original.trim();
    !text.is_empty()
        && text.matches("```").count() % 2 == 0
        && (!text.contains('{') || has_whole_object(text))
}

fn has_whole_object(text: &str) -> bool {
    let (mut depth, mut quoted, mut escaped) = (0_u32, false, false);
    for c in text.chars().skip_while(|c| *c != '{') {
        if quoted {
            quoted = escaped || c != '"';
            escaped = !escaped && c == '\\';
            continue;
        }
        match c {
            '"' => quoted = true,
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Whether a rewrite of an unreadable report may end in approval: the original
/// verdict was a whole object that said approve, and nothing in it or in the
/// report beside it reads as a no. Anything doubtful is left to a new review,
/// which costs one run; a wrong yes merges.
pub fn may_repair_to_approval(verdict: &str, report: &str) -> bool {
    if !repairable(verdict) || !has_whole_object(verdict) {
        return false;
    }
    let mut texts = vec![verdict.to_owned(), report.to_owned()];
    // Decodes escapes, so no word hides behind them.
    let start = verdict.find('{').unwrap_or_default();
    let mut values = serde_json::Deserializer::from_str(&verdict[start..]).into_iter::<Value>();
    if let Some(Ok(value)) = values.next() {
        texts.push(value.to_string());
    }
    let words: Vec<Vec<String>> = texts.iter().map(|t| words(t)).collect();
    words.first().is_some_and(|w| says_approve(w)) && !words.iter().any(|w| says_no(w))
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

fn following(words: &[String], at: usize) -> impl Iterator<Item = &str> {
    words
        .iter()
        .skip(at + 1)
        .map(String::as_str)
        .filter(|w| *w != "is")
}

fn says_approve(words: &[String]) -> bool {
    words.iter().enumerate().any(|(i, w)| {
        w == "decision" && matches!(following(words, i).next(), Some("approve" | "approved"))
    })
}

fn says_no(words: &[String]) -> bool {
    words.iter().enumerate().any(|(i, word)| {
        let next = following(words, i).next().unwrap_or_default();
        let before = i.checked_sub(1).and_then(|p| words.get(p));
        let soon = |wanted: &[&str], within: usize| {
            following(words, i)
                .take(within)
                .any(|w| wanted.contains(&w))
        };
        match word.as_str() {
            "poor" | "unmet" | "notmet" | "cannot" => true,
            w if w.starts_with("reject") => true,
            "not" => soon(
                &["met", "approve", "approved", "merge", "merged", "mergeable"],
                3,
            ),
            "blocking" => !matches!(before, Some(w) if w == "non") && next != "false",
            "decision" => !matches!(next, "approve" | "approved"),
            "merge" => {
                matches!(next, "no" | "false")
                    || (before.is_some_and(|w| w == "would") && !matches!(next, "true" | "yes"))
            }
            "answer" => !matches!(next, "yes" | "good" | "true"),
            "result" => !(next == "met" || (next == "not" && soon(&["verified"], 2))),
            "asked" => soon(&["no", "false"], 2),
            "quality" => soon(&["bad", "no"], 2),
            "changes" => next == "requested" || before.is_some_and(|w| w.starts_with("request")),
            _ => false,
        }
    })
}

/// Loads a report saved before reviews wrote `review.json`. Such a report is
/// read by its tagged findings, with prose after them taken as commentary.
pub fn parse_saved(text: &str) -> Result<Vec<Finding>, ReviewError> {
    let found = sections(text);
    let (_, body) = found
        .iter()
        .find(|(title, _)| title == "findings")
        .ok_or(ReviewError::MissingFindings)?;
    let mut findings: Vec<Finding> = Vec::new();
    let mut said_none = false;
    for line in body.lines().filter(|l| !l.trim().is_empty()) {
        let trimmed = line.trim();
        if is_none(trimmed) {
            said_none = true;
        } else if let Some(finding) = tagged(trimmed) {
            findings.push(finding);
        } else if !line.starts_with(char::is_whitespace) && is_list_item(trimmed) {
            return Err(ReviewError::Unclassified(unlisted(trimmed).to_owned()));
        } else if let Some(last) = findings.last_mut() {
            last.text.push(' ');
            last.text.push_str(trimmed);
        } else if !said_none {
            return Err(ReviewError::Unclassified(trimmed.to_owned()));
        }
    }
    if findings.is_empty() && !said_none {
        return Err(ReviewError::EmptyFindings);
    }
    Ok(findings)
}

fn is_none(line: &str) -> bool {
    matches!(
        line.trim_end_matches('.').to_lowercase().as_str(),
        "none" | "- none" | "* none"
    )
}

fn tagged(line: &str) -> Option<Finding> {
    let bullet = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))?;
    [("[non-blocking]", false), ("[blocking]", true)]
        .into_iter()
        .find_map(|(tag, blocking)| {
            let head = bullet.get(..tag.len())?;
            head.eq_ignore_ascii_case(tag).then(|| Finding {
                blocking,
                text: bullet
                    .get(tag.len()..)
                    .unwrap_or_default()
                    .trim()
                    .to_owned(),
            })
        })
}

fn is_list_item(line: &str) -> bool {
    unlisted(line) != line
}

fn unlisted(line: &str) -> &str {
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return rest;
    }
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    match line.get(digits..) {
        Some(rest) if digits > 0 => rest
            .strip_prefix(". ")
            .or_else(|| rest.strip_prefix(") "))
            .unwrap_or(line),
        _ => line,
    }
}

pub fn blocking(findings: &[Finding]) -> Vec<&Finding> {
    findings.iter().filter(|f| f.blocking).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Clean,
    Fix,
    Leftover(Vec<Feedback>),
}

pub fn decide(findings: &[Finding], fix_rounds_done: u32, can_plan_fix: bool) -> Decision {
    let blocking = blocking(findings);
    if blocking.is_empty() {
        return Decision::Clean;
    }
    if fix_rounds_done < MAX_FIX_ROUNDS && can_plan_fix {
        return Decision::Fix;
    }
    Decision::Leftover(
        blocking
            .into_iter()
            .map(|f| Feedback {
                kind: "risk".to_owned(),
                severity: "high".to_owned(),
                text: format!("unresolved review finding: {}", f.text),
                confidence: None,
                evidence: None,
                alternatives: Vec::new(),
                impact: Some(format!(
                    "shipped after {fix_rounds_done} fix round(s) with this finding still open"
                )),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const REPORT: &str = "# Review\n\n## Findings\n- [blocking] null deref in parser\n- [non-blocking] rename helper\n\n## Summary\nok\n";

    fn finding(blocking: bool, text: &str) -> Finding {
        Finding {
            blocking,
            text: text.to_owned(),
        }
    }

    fn approval() -> Value {
        json!({
            "decision": "approve",
            "would_merge": true,
            "does_what_was_asked": {"answer": "yes", "why": "it adds the flag"},
            "code_quality": {"answer": "good", "why": "small and tested"},
            "findings": [{"blocking": false, "text": "rename a helper", "evidence": "a.rs:1"}],
            "criteria": [{"text": "flag works", "result": "met", "proof": "test flag"}]
        })
    }

    fn with(pointer: &str, value: Value) -> String {
        let mut verdict = approval();
        if let Some(slot) = verdict.pointer_mut(pointer) {
            *slot = value;
        }
        verdict.to_string()
    }

    fn approves(text: &str) -> bool {
        Verdict::read(text).is_ok_and(|v| v.approves())
    }

    #[test]
    fn a_complete_approval_with_minor_findings_approves() {
        assert!(approves(&approval().to_string()));
    }

    #[test]
    fn any_single_negative_answer_rejects_with_a_concrete_reason() {
        for (pointer, value, reason) in [
            ("/decision", json!("reject"), "decided reject"),
            ("/would_merge", json!(false), "would not merge"),
            (
                "/does_what_was_asked/answer",
                json!("no"),
                "what was asked: it adds the flag",
            ),
            (
                "/code_quality/answer",
                json!("poor"),
                "poor: small and tested",
            ),
            ("/findings/0/blocking", json!(true), "rename a helper"),
            (
                "/criteria/0/result",
                json!("not_met"),
                "not met: flag works (test flag)",
            ),
        ] {
            let verdict = Verdict::read(&with(pointer, value)).map(|v| (v.approves(), v.render()));
            assert!(
                matches!(&verdict, Ok((false, fix)) if fix.contains(reason)),
                "{pointer}: {verdict:?}"
            );
        }
    }

    #[test]
    fn an_unverified_criterion_is_passed_on_without_blocking() {
        let verdict = Verdict::read(&with("/criteria/0/result", json!("not_verified")));
        assert!(verdict.is_ok_and(|v| v.approves() && v.unverified() == ["flag works (test flag)"]));
    }

    #[test]
    fn numbered_unbulleted_prose_and_empty_findings_are_never_approval() {
        for findings in [
            json!(["1. the merge drops data"]),
            json!("the merge drops data"),
            json!([{"blocking": false, "text": "", "evidence": "a.rs:1"}]),
            json!([{"blocking": false, "text": "x", "evidence": " "}]),
            json!([["x"]]),
        ] {
            assert!(
                !approves(&with("/findings", findings.clone())),
                "{findings}"
            );
        }
        for report in [
            "",
            "## Findings\n1. the merge drops data",
            "Looks good to me.",
        ] {
            assert!(Verdict::read(report).is_err(), "{report:?}");
        }
    }

    #[test]
    fn unknown_missing_or_mistyped_fields_and_empty_reasons_are_unreadable() {
        let fields = [
            "decision",
            "would_merge",
            "does_what_was_asked",
            "code_quality",
            "findings",
            "criteria",
        ];
        for field in fields {
            let mut verdict = approval();
            if let Some(map) = verdict.as_object_mut() {
                map.remove(field);
            }
            assert!(Verdict::read(&verdict.to_string()).is_err(), "no {field}");
        }
        let mut extra = approval();
        if let Some(map) = extra.as_object_mut() {
            map.insert("note".to_owned(), json!("do not merge"));
        }
        for text in [
            extra.to_string(),
            with("/would_merge", json!("true")),
            with("/decision", json!({"approve": null})),
            with("/does_what_was_asked", json!(["yes", "it does"])),
            with("/does_what_was_asked/why", json!("")),
            with("/code_quality/why", json!("  ")),
            with("/criteria/0/proof", json!("")),
            approval()
                .to_string()
                .replacen('{', "{\"would_merge\":false,", 1),
            format!("{} trailing", approval()),
        ] {
            assert!(Verdict::read(&text).is_err(), "{text}");
        }
    }

    #[test]
    fn prose_about_merging_does_not_block_an_approval() {
        for why in [
            "it must not be merged into a release without a changelog",
            "do not merge the two maps; keeping them apart is right",
            "a change that cannot be merged twice is what the test proves",
        ] {
            assert!(approves(&with("/code_quality/why", json!(why))), "{why}");
        }
    }

    #[test]
    fn an_empty_or_cut_off_report_is_not_repairable() {
        for original in ["", "  \n", "{\"decision\":\"approve\",", "```json\n{}", "{"] {
            assert!(!repairable(original), "{original:?}");
        }
        assert!(repairable("## Decision\napprove"));
        assert!(repairable("{\"decision\": \"approve\", \"note\": \"}\"}"));
    }

    #[test]
    fn a_repair_may_approve_only_a_clear_approval() {
        let mut extra = approval();
        if let Some(map) = extra.as_object_mut() {
            map.insert("note".to_owned(), json!("fine"));
        }
        let extra = extra.to_string();
        assert!(may_repair_to_approval(
            &extra,
            "Looks good. Non-blocking: a name."
        ));
        for report in [
            "- **[blocking]** data loss",
            "## Decision: reject",
            "**Decision:** reject",
            "## Code quality\n**Poor**",
            "  - [not-met] the flag",
            "## Does what was asked\nNo",
            "This should not be merged.",
        ] {
            assert!(!may_repair_to_approval(&extra, report), "{report:?}");
            assert!(
                !may_repair_to_approval(&format!("{extra}\n{report}"), ""),
                "{report:?}"
            );
        }
        for original in [
            "",
            "## Decision\napprove",
            "{\"findings\": []}",
            "{\"decision\": \"approve\", \"would_merge\": false}",
            "{\"decision\": \"approve\", \"ok\": \"\\u0072eject\"}",
            "{\"decision\": \"approve\", \"asked\": {\"answer\": \"no\"}}",
            "{\"decision\": \"approve\", \"criteria\": [{\"result\": \"failed\"}]}",
            "{\"decision\": \"approve\", \"findings\": [{\"blocking\": \"yes\"}]}",
        ] {
            assert!(!may_repair_to_approval(original, ""), "{original:?}");
        }
    }

    #[test]
    fn saved_reports_from_before_the_verdict_still_load() {
        let saved = "## Findings\n- [non-blocking] rename helper\n  in two places\nmore commentary\n\n## Summary\nok\n";
        assert_eq!(
            parse_saved(saved),
            Ok(vec![finding(
                false,
                "rename helper in two places more commentary"
            )])
        );
        assert_eq!(parse_saved("## Findings\nNone.\nTests pass.\n"), Ok(vec![]));
        for bad in [
            "## Findings\n",
            "## Findings\n1. broken\n",
            "## Findings\nbroken\n",
        ] {
            assert!(parse_saved(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn findings_are_classified_blocking_or_not() {
        assert_eq!(
            parse_saved(REPORT),
            Ok(vec![
                finding(true, "null deref in parser"),
                finding(false, "rename helper")
            ])
        );
    }

    #[test]
    fn star_bullets_and_trailing_prose_are_accepted() {
        let report = "## Findings\n* [blocking] fmt fails\n  on two files\n- [non-blocking] nit\n\nThe rest matches the spec.\n\n## Summary\nok\n";
        assert_eq!(
            parse_saved(report),
            Ok(vec![
                finding(true, "fmt fails on two files"),
                finding(false, "nit The rest matches the spec.")
            ])
        );
        assert!(parse_saved("## Findings\nAll good.\n").is_err());
    }

    #[test]
    fn a_none_report_has_no_findings() {
        assert_eq!(parse_saved("## Findings\nNone\n"), Ok(vec![]));
    }

    #[test]
    fn a_report_without_findings_section_or_with_unclassified_ones_is_invalid() {
        assert_eq!(
            parse_saved("## Summary\nx\n"),
            Err(ReviewError::MissingFindings)
        );
        assert_eq!(
            parse_saved("## Findings\n- looks odd\n"),
            Err(ReviewError::Unclassified("looks odd".into()))
        );
    }

    #[test]
    fn only_blocking_findings_plan_a_fix_and_only_under_the_cap() {
        let findings = [finding(true, "bug"), finding(false, "nit")];
        assert_eq!(decide(&[finding(false, "nit")], 0, true), Decision::Clean);
        assert_eq!(decide(&findings, 0, true), Decision::Fix);
        assert_eq!(decide(&findings, 1, true), Decision::Fix);
    }

    #[test]
    fn after_two_fix_rounds_blocking_leftovers_become_high_risk_entries() {
        let findings = [finding(true, "bug"), finding(false, "nit")];
        let entries = match decide(&findings, 2, true) {
            Decision::Leftover(entries) => entries,
            _ => Vec::new(),
        };
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries
                .first()
                .map(|e| (e.kind.as_str(), e.severity.as_str())),
            Some(("risk", "high"))
        );
        assert!(entries.first().is_some_and(|e| e.text.contains("bug")));
    }

    #[test]
    fn a_plan_that_cannot_grow_leaves_the_findings_as_risks() {
        assert!(matches!(
            decide(&[finding(true, "bug")], 0, false),
            Decision::Leftover(_)
        ));
    }
}
