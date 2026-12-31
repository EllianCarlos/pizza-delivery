//! The files a review leaves in its stage directory. Each attempt starts from
//! none, so nothing an earlier attempt wrote is read as its verdict.
use std::io::ErrorKind;

use super::*;

const CURRENT: &str = "review";
/// The first report any attempt of the stage wrote.
const FIRST: &str = "review-first";
/// The report whose format could not be read, which the repair rewrites.
const UNREADABLE: &str = "review-unreadable";
/// The first readable rejection, which no later attempt overrides.
const REJECTED: &str = "review-rejected";

/// `<stem>.json`, the verdict, and `<stem>.md`, the report for people.
pub(super) struct Report {
    verdict: Option<String>,
    text: Option<String>,
}

impl Report {
    fn load(dir: &Path, stem: &str) -> Result<Self> {
        let read = |extension: &str| -> Result<Option<String>> {
            match std::fs::read(dir.join(format!("{stem}.{extension}"))) {
                Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
                Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.into()),
            }
        };
        Ok(Self {
            verdict: read("json")?,
            text: read("md")?,
        })
    }

    fn store(&self, dir: &Path, stem: &str) -> Result<()> {
        for (extension, content) in [("json", &self.verdict), ("md", &self.text)] {
            let path = dir.join(format!("{stem}.{extension}"));
            match content {
                Some(content) => std::fs::write(path, content)?,
                None => remove(&path)?,
            }
        }
        Ok(())
    }

    fn is_empty(&self) -> bool {
        self.verdict.is_none() && self.text.is_none()
    }

    fn ruling(&self) -> Result<review::Verdict, String> {
        let text = self
            .verdict
            .as_deref()
            .ok_or("agent wrote no review.json")?;
        review::Verdict::read(text).map_err(|e| e.to_string())
    }

    /// What a repair rewrites: the verdict, or the report when there is none.
    fn original(&self) -> &str {
        match &self.verdict {
            Some(verdict) if !verdict.trim().is_empty() => verdict,
            _ => self.text.as_deref().unwrap_or_default(),
        }
    }

    /// Both files, as a prompt shows them.
    pub(super) fn quoted(&self) -> String {
        [("review.json", &self.verdict), ("review.md", &self.text)]
            .into_iter()
            .filter_map(|(name, content)| Some(format!("{name}:\n{}", content.as_deref()?)))
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

fn format_failures(events: &[Event], stage_id: &str) -> usize {
    retry_history(events, stage_id)
        .iter()
        .filter(|cause| **cause == RetryCause::ReviewFormat)
        .count()
}

/// What the next review attempt is given.
pub(super) enum Earlier {
    /// Rewrite this report in the right format.
    Repair(Report),
    /// Review again, with the stage's first report as input.
    Input(Report),
    Nothing,
}

/// One format failure earns a repair when there is a whole report to rewrite.
pub(super) fn earlier_report(dir: &Path, events: &[Event], stage_id: &str) -> Result<Earlier> {
    let unreadable = Report::load(dir, UNREADABLE)?;
    if format_failures(events, stage_id) == 1 && review::repairable(unreadable.original()) {
        return Ok(Earlier::Repair(unreadable));
    }
    let first = Report::load(dir, FIRST)?;
    Ok(if first.is_empty() {
        Earlier::Nothing
    } else {
        Earlier::Input(first)
    })
}

impl Worker<'_> {
    /// Copies the first report and the first rejection aside.
    fn keep_review(&self, claimed: &Claimed, run: &StageRun) -> Result<()> {
        let dir = self.config.data_dir.join(&run.relative);
        let report = Report::load(&dir, CURRENT)?;
        if report.is_empty() {
            return Ok(());
        }
        if Report::load(&dir, FIRST)?.is_empty() {
            report.store(&dir, FIRST)?;
            self.record_report(claimed, run, FIRST, &report, ["review-first-report"; 2])?;
        }
        if report.ruling().is_ok_and(|v| !v.approves()) && Report::load(&dir, REJECTED)?.is_empty()
        {
            report.store(&dir, REJECTED)?;
        }
        Ok(())
    }

    fn record_report(
        &self,
        claimed: &Claimed,
        run: &StageRun,
        stem: &str,
        report: &Report,
        [text_kind, verdict_kind]: [&str; 2],
    ) -> Result<()> {
        // The verdict goes last: readers take the latest of the two.
        for (content, extension, kind) in [
            (&report.text, "md", text_kind),
            (&report.verdict, "json", verdict_kind),
        ] {
            if content.is_some() {
                let relative = run.relative.join(format!("{stem}.{extension}"));
                self.record_artifact(&claimed.job.id, &claimed.stage_id, kind, &relative)?;
            }
        }
        Ok(())
    }

    pub(super) fn clear_review(&self, claimed: &Claimed, run: &StageRun) -> Result<()> {
        // An attempt that was cut short never had its report looked at.
        self.keep_review(claimed, run)?;
        let dir = self.config.data_dir.join(&run.relative);
        remove(&dir.join("review.json"))?;
        remove(&dir.join("review.md"))
    }

    /// Settles an attempt whose verdict cannot be used. This comes before the
    /// handoff is looked at, so a bad handoff cannot hide a bad verdict.
    pub(super) fn unusable_verdict(
        &self,
        claimed: &Claimed,
        run: &StageRun,
    ) -> Result<Option<Verdict>> {
        self.keep_review(claimed, run)?;
        let dir = self.config.data_dir.join(&run.relative);
        let report = Report::load(&dir, CURRENT)?;
        let events = self.with_store(|s| s.read_timeline(&claimed.job.id))?;
        let failures = format_failures(&events, &claimed.stage_id);
        let original = match earlier_report(&dir, &events, &claimed.stage_id)? {
            Earlier::Repair(original) => Some(original),
            _ => None,
        };
        let reason = match (report.ruling(), &original) {
            (Ok(ruling), Some(original))
                if ruling.approves()
                    && !review::may_repair_to_approval(
                        original.verdict.as_deref().unwrap_or_default(),
                        original.text.as_deref().unwrap_or_default(),
                    ) =>
            {
                "the repair approves what the original report does not clearly approve".to_owned()
            }
            (Ok(_), _) => return Ok(None),
            (Err(reason), _) => reason,
        };
        if failures == 0 {
            report.store(&dir, UNREADABLE)?;
        }
        let reviewed_anew = failures >= 2 || (failures == 1 && original.is_none());
        let reason = format!("invalid review: {reason}");
        Ok(Some(if reviewed_anew {
            Verdict::Fail(format!("{reason}; the new review was unreadable too"))
        } else {
            Verdict::Retry(RetryCause::ReviewFormat, reason)
        }))
    }

    /// Records the verdict that stands and returns what it passes on.
    pub(super) fn accept_review(
        &self,
        claimed: &Claimed,
        run: &StageRun,
    ) -> Result<Result<Vec<Feedback>, String>> {
        let dir = self.config.data_dir.join(&run.relative);
        let mut report = Report::load(&dir, CURRENT)?;
        let mut ruling = match report.ruling() {
            Ok(ruling) => ruling,
            Err(reason) => return Ok(Err(format!("invalid review: {reason}"))),
        };
        let rejected = Report::load(&dir, REJECTED)?;
        if let (true, Ok(held)) = (ruling.approves(), rejected.ruling()) {
            rejected.store(&dir, CURRENT)?;
            (report, ruling) = (rejected, held);
        }
        let kinds = ["review-report", "review-verdict"];
        self.record_report(claimed, run, CURRENT, &report, kinds)?;
        let unverified = ruling.unverified();
        Ok(Ok(if ruling.approves() && !unverified.is_empty() {
            let text = format!("the review could not verify: {}", unverified.join("; "));
            vec![Feedback::new("risk", "low", text, None)]
        } else {
            Vec::new()
        }))
    }
}
