use thiserror::Error;

use crate::handoff::sections;
use crate::triage::Feedback;

pub const MAX_FIX_ROUNDS: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReviewError {
    #[error("review report has no 'Decision' section saying approve or reject")]
    Decision,
    #[error("review report has no 'Does what was asked' section starting with yes or no")]
    Asked,
    #[error("review report has no 'Code quality' section starting with good or poor")]
    Quality,
    #[error("review report has no 'Findings' section")]
    MissingFindings,
    #[error("review report has an empty 'Findings' section; write None when there are none")]
    EmptyFindings,
    #[error("finding is not classified as [blocking] or [non-blocking]: {0}")]
    Unclassified(String),
    #[error("finding has no 'Evidence:' line: {0}")]
    NoEvidence(String),
    #[error("review report has no 'Criteria' section listing [met], [not-met] or [not-verified], or None")]
    Criteria,
    #[error("review report has more than one '{0}' section")]
    Repeated(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub blocking: bool,
    pub text: String,
}

const ASKED: &str = "does what was asked";

/// Wordings that hold a change back wherever in a report they appear.
const HOLDS: [&str; 9] = [
    "should not be merged",
    "shouldn't be merged",
    "must not be merged",
    "cannot be merged",
    "do not merge",
    "don't merge",
    "not ready to merge",
    "not safe to merge",
    "not mergeable",
];

/// Parses a new review verdict. Anything that does not follow the format is
/// an error, never an approval. A rejection, an unmet criterion or a hold in
/// the text always yields at least one blocking finding.
pub fn parse_report(text: &str) -> Result<Vec<Finding>, ReviewError> {
    let found = sections(text);
    let rejected = match section(&found, "decision", "Decision")? {
        None => return Err(ReviewError::Decision),
        Some(body) => match body.trim().trim_matches(['*', '.']).to_lowercase().as_str() {
            "approve" => false,
            "reject" => true,
            _ => return Err(ReviewError::Decision),
        },
    };
    let asked = section(&found, ASKED, "Does what was asked")?;
    let (delivers, why_not) = answer(asked, ["yes", "no"]).ok_or(ReviewError::Asked)?;
    let quality = section(&found, "code quality", "Code quality")?;
    let (sound, why_poor) = answer(quality, ["good", "poor"]).ok_or(ReviewError::Quality)?;
    let body = section(&found, "findings", "Findings")?.ok_or(ReviewError::MissingFindings)?;
    let mut findings = strict_findings(body)?;
    if !delivers {
        findings.push(held(format!(
            "the change does not do what was asked. {why_not}"
        )));
    }
    if !sound {
        findings.push(held(format!("the code is not good enough. {why_poor}")));
    }
    let criteria = section(&found, "criteria", "Criteria")?.ok_or(ReviewError::Criteria)?;
    for unmet in unmet_criteria(criteria)? {
        findings.push(held(format!("acceptance criterion not met: {unmet}")));
    }
    add_holds(text, &mut findings);
    if rejected && blocking(&findings).is_empty() {
        findings.push(held("the review rejected the change".to_owned()));
    }
    Ok(findings)
}

/// Loads a recorded report, including ones saved before reviews carried a
/// decision. Those are read by their tagged findings, with prose after them
/// taken as commentary.
pub fn parse_saved(text: &str) -> Result<Vec<Finding>, ReviewError> {
    let found = sections(text);
    if found.iter().any(|(title, _)| title == "decision") {
        return parse_report(text);
    }
    let body = section(&found, "findings", "Findings")?.ok_or(ReviewError::MissingFindings)?;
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
    add_holds(text, &mut findings);
    Ok(findings)
}

/// The line by which a report, readable or not, holds the change back.
pub fn hold_line(text: &str) -> Option<&str> {
    let mut section = String::new();
    text.lines().map(str::trim).find(|line| {
        if let Some(title) = line.strip_prefix("## ") {
            section = title.trim().to_lowercase();
            return false;
        }
        says_hold(line)
            || unlisted(line).to_lowercase().starts_with("[blocking]")
            || (section == "decision" && first_word(line) == "reject")
            || (section == ASKED && first_word(line) == "no")
    })
}

/// When a later report approves what the first, badly formatted one held
/// back, the hold stands: returns the report to record instead.
pub fn carry_hold(first: &str, later: &str) -> Option<String> {
    let line = hold_line(first)?;
    if !blocking(&parse_report(later).ok()?).is_empty() {
        return None;
    }
    Some(format!(
        "## Decision\nreject\n\n## Findings\n- [blocking] the first review of this stage held the change back: {line}\n  Evidence: review-first.md\n\n## Does what was asked\nyes\n\n## Code quality\ngood\n\n## Criteria\nNone\n\n## Later report\n\n{}",
        later.replace("## ", "### ")
    ))
}

fn first_word(line: &str) -> String {
    line.split(|c: char| !c.is_alphanumeric())
        .find(|word| !word.is_empty())
        .unwrap_or_default()
        .to_lowercase()
}

/// A section whose first line is one of two words, `[positive, negative]`,
/// with any explanation on the lines after it.
fn answer(body: Option<&str>, [positive, negative]: [&str; 2]) -> Option<(bool, String)> {
    let mut lines = body?.lines().map(str::trim).filter(|l| !l.is_empty());
    let said = lines.next()?.trim_matches(['*', '.']).to_lowercase();
    let why = lines.collect::<Vec<_>>().join(" ");
    (said == positive || said == negative).then(|| (said == positive, why))
}

fn section<'a>(
    found: &'a [(String, String)],
    title: &str,
    name: &'static str,
) -> Result<Option<&'a str>, ReviewError> {
    let mut matching = found.iter().filter(|(t, _)| t == title);
    let first = matching.next();
    if matching.next().is_some() {
        return Err(ReviewError::Repeated(name));
    }
    Ok(first.map(|(_, body)| body.as_str()))
}

fn is_none(line: &str) -> bool {
    matches!(
        line.trim_end_matches('.').to_lowercase().as_str(),
        "none" | "- none" | "* none"
    )
}

fn bullet(line: &str) -> Option<&str> {
    line.strip_prefix("- ").or_else(|| line.strip_prefix("* "))
}

fn after_tag<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let head = text.get(..tag.len())?;
    head.eq_ignore_ascii_case(tag)
        .then(|| text[tag.len()..].trim())
}

fn tagged(line: &str) -> Option<Finding> {
    let item = bullet(line)?;
    let (blocking, text) = match after_tag(item, "[blocking]") {
        Some(text) => (true, text),
        None => (false, after_tag(item, "[non-blocking]")?),
    };
    Some(Finding {
        blocking,
        text: text.to_owned(),
    })
}

fn is_list_item(line: &str) -> bool {
    unlisted(line).len() < line.len()
}

/// `line` without a leading bullet or number.
fn unlisted(line: &str) -> &str {
    if let Some(rest) = bullet(line) {
        return rest.trim_start();
    }
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    match line[digits..].strip_prefix(['.', ')']) {
        Some(rest) if digits > 0 => rest.trim_start(),
        _ => line,
    }
}

fn says_hold(line: &str) -> bool {
    // Quoted and code spans talk about a phrase; they do not say it.
    let said = ['`', '"'].iter().fold(line.to_lowercase(), |text, quote| {
        text.split(*quote).step_by(2).collect::<Vec<_>>().join(" ")
    });
    HOLDS.iter().any(|hold| said.contains(hold))
}

fn held(text: String) -> Finding {
    Finding {
        blocking: true,
        text,
    }
}

fn add_holds(text: &str, findings: &mut Vec<Finding>) {
    if blocking(findings).is_empty() {
        if let Some(line) = hold_line(text) {
            findings.push(held(format!("the report holds the change back: {line}")));
        }
    }
}

fn strict_findings(body: &str) -> Result<Vec<Finding>, ReviewError> {
    let lines: Vec<&str> = body.lines().filter(|l| !l.trim().is_empty()).collect();
    match lines.as_slice() {
        [] => return Err(ReviewError::EmptyFindings),
        [only] if is_none(only.trim()) => return Ok(Vec::new()),
        _ => {}
    }
    let mut findings: Vec<(Finding, bool)> = Vec::new();
    for line in lines {
        let trimmed = line.trim();
        let unclassified = || ReviewError::Unclassified(trimmed.to_owned());
        if !line.starts_with(char::is_whitespace) {
            findings.push((tagged(trimmed).ok_or_else(unclassified)?, false));
            continue;
        }
        let (last, has_evidence) = findings.last_mut().ok_or_else(unclassified)?;
        if after_tag(unlisted(trimmed), "[blocking]").is_some() {
            return Err(unclassified());
        }
        *has_evidence |= after_tag(unlisted(trimmed), "evidence:").is_some();
        last.text.push(' ');
        last.text.push_str(trimmed);
    }
    findings
        .into_iter()
        .map(|(finding, has_evidence)| match has_evidence {
            true => Ok(finding),
            false => Err(ReviewError::NoEvidence(finding.text)),
        })
        .collect()
}

fn unmet_criteria(body: &str) -> Result<Vec<String>, ReviewError> {
    let lines: Vec<&str> = body.lines().filter(|l| !l.trim().is_empty()).collect();
    match lines.as_slice() {
        [] => return Err(ReviewError::Criteria),
        [only] if is_none(only.trim()) => return Ok(Vec::new()),
        _ => {}
    }
    let mut unmet = Vec::new();
    let mut listed = false;
    for line in lines {
        if line.starts_with(char::is_whitespace) && listed {
            continue;
        }
        let item = bullet(line).ok_or(ReviewError::Criteria)?;
        if let Some(text) = after_tag(item, "[not-met]") {
            unmet.push(text.to_owned());
        } else if after_tag(item, "[met]").is_none() && after_tag(item, "[not-verified]").is_none()
        {
            return Err(ReviewError::Criteria);
        }
        listed = true;
    }
    Ok(unmet)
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
    use super::*;

    const REPORT: &str = "# Review\n\n## Findings\n- [blocking] null deref in parser\n- [non-blocking] rename helper\n\n## Summary\nok\n";

    fn finding(blocking: bool, text: &str) -> Finding {
        Finding {
            blocking,
            text: text.into(),
        }
    }

    fn verdict(decision: &str, findings: &str, criteria: &str) -> String {
        format!("## Decision\n{decision}\n\n## Does what was asked\nyes\n\n## Code quality\ngood\n\n## Findings\n{findings}\n\n## Criteria\n{criteria}\n")
    }

    fn approved(report: &str) -> bool {
        parse_report(report).is_ok_and(|f| blocking(&f).is_empty())
    }

    #[test]
    fn a_structured_approval_with_evidence_is_approved() {
        assert!(approved(&verdict("approve", "None", "None")));
        assert!(approved(&verdict(
            "approve",
            "- [non-blocking] nit\n  Evidence: a.rs:1",
            "- [met] it works: test x\n- [not-verified] it is fast"
        )));
    }

    #[test]
    fn numbered_unbulleted_prose_and_empty_findings_are_never_approval() {
        for findings in [
            "1. [blocking] broken",
            "[blocking] broken",
            "Looks fine to me.",
            "",
            "None\nbut the login is broken",
            "- [non-blocking] nit\n  Evidence: a\nalso the login is broken",
            "- [non-blocking] nit\n  Evidence: a\n  - [blocking] broken",
            "- [non-blocking] nit without evidence",
        ] {
            let report = verdict("approve", findings, "None");
            assert!(parse_report(&report).is_err(), "{findings:?}");
            assert!(!approved(&format!("## Findings\n{findings}\n")));
        }
    }

    #[test]
    fn a_report_missing_any_part_of_the_verdict_is_unreadable() {
        for report in [
            "## Findings\nNone\n".to_owned(),
            "## Decision\napprove\n## Findings\nNone\n".to_owned(),
            verdict("maybe", "None", "None"),
            verdict("approve", "None", "it all works"),
            format!("{}## Findings\nNone\n", verdict("approve", "None", "None")),
        ] {
            assert!(parse_report(&report).is_err(), "{report:?}");
        }
    }

    #[test]
    fn a_rejection_an_unmet_criterion_or_a_hold_is_blocking() {
        for report in [
            verdict("reject", "None", "None"),
            verdict("approve", "None", "- [not-met] spec files removed"),
            verdict(
                "approve",
                "- [non-blocking] This should not be merged.\n  Evidence: d",
                "None",
            ),
            format!(
                "{}## Summary\nDo not merge.\n",
                verdict("approve", "None", "None")
            ),
            format!(
                "{}## Summary\n1. [blocking] broken\n",
                verdict("approve", "None", "None")
            ),
        ] {
            assert!(!approved(&report), "{report:?}");
            assert!(parse_report(&report).is_ok(), "{report:?}");
        }
    }

    #[test]
    fn what_was_asked_and_code_quality_are_answered_separately() {
        let clean = verdict("approve", "None", "None");
        for wrong in [
            clean.replace("asked\nyes", "asked\nno\nOnly spec files were added."),
            clean.replace("quality\ngood", "quality\npoor"),
        ] {
            assert!(parse_report(&wrong).is_ok(), "{wrong:?}");
            assert!(!approved(&wrong), "{wrong:?}");
        }
        for unanswered in [
            clean.replace("## Does what was asked\nyes\n", ""),
            clean.replace("## Code quality\ngood\n", ""),
            clean.replace("asked\nyes", "asked\nmostly"),
        ] {
            assert!(parse_report(&unanswered).is_err(), "{unanswered:?}");
        }
        assert!(hold_line("## Does what was asked\nNo, it adds spec files").is_some());
        assert!(hold_line("## Code quality\nnothing to add").is_none());
    }

    #[test]
    fn a_hold_in_an_unreadable_first_report_survives_a_later_approval() {
        let later = verdict("approve", "None", "None");
        for first in [
            "1. [blocking] null deref",
            "This should not be merged.",
            "## Decision\nReject, the page is broken",
        ] {
            let carried = carry_hold(first, &later);
            assert!(carried.is_some_and(|r| parse_report(&r).is_ok() && !approved(&r)));
        }
        assert_eq!(carry_hold("1. rename a helper", &later), None);
    }

    #[test]
    fn a_quoted_hold_phrase_is_not_a_hold() {
        assert!(approved(&verdict(
            "approve",
            "- [non-blocking] the `do not merge` label and \"should not be merged\" text are handled\n  Evidence: a",
            "None"
        )));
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
        let held = parse_saved("## Findings\n- [non-blocking] should not be merged\n");
        assert!(held.is_ok_and(|f| !blocking(&f).is_empty()));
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
