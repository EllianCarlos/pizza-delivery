use super::verdicts::{earlier_report, Earlier};
use super::*;

impl Worker<'_> {
    pub(super) fn templates(&self) -> Templates {
        PIPELINE_STAGES
            .iter()
            .fold(Templates::embedded(), |templates, name| {
                let text = std::fs::read_to_string(
                    self.config
                        .data_dir
                        .join("prompts")
                        .join(format!("{name}.md")),
                );
                match text {
                    Ok(text) => templates
                        .clone()
                        .with_override(name, &text)
                        .unwrap_or(templates),
                    Err(_) => templates,
                }
            })
    }

    pub(super) fn read_data(&self, relative: &str) -> Option<String> {
        std::fs::read_to_string(self.config.data_dir.join(relative)).ok()
    }

    /// Assumptions recorded by the handoffs of every other stage of the job.
    pub(super) fn earlier_assumptions(&self, events: &[Event], stage_id: &str) -> Vec<String> {
        let handoffs: Vec<String> = events
            .iter()
            .filter_map(|e| match &e.payload {
                EventPayload::HandoffWritten { path }
                    if e.stage_id.as_deref() != Some(stage_id) =>
                {
                    self.read_data(path)
                }
                _ => None,
            })
            .collect();
        inherited_assumptions(handoffs.iter().map(String::as_str))
    }

    pub(super) fn render_prompt(
        &self,
        claimed: &Claimed,
        run: &StageRun,
    ) -> Result<Option<Rendered>> {
        let events = self.with_store(|s| s.read_timeline(&claimed.job.id))?;
        let previous = events.iter().rev().find_map(|e| match &e.payload {
            EventPayload::HandoffWritten { path }
                if e.stage_id.as_deref() != Some(claimed.stage_id.as_str()) =>
            {
                self.read_data(path)
            }
            _ => None,
        });
        let report = events.iter().rev().find_map(|e| match &e.payload {
            EventPayload::ArtifactRecorded { kind, path, .. } if kind == "review-verdict" => {
                let ruling = review::Verdict::read(&self.read_data(path)?).ok()?;
                Some(ruling.render())
            }
            EventPayload::ArtifactRecorded { kind, path, .. }
                if kind == "review-report" || kind == "ci-failure" =>
            {
                self.read_data(path)
            }
            _ => None,
        });
        let inherited = self.earlier_assumptions(&events, &claimed.stage_id);
        let artifact_dir = self.config.data_dir.join(&run.relative);
        let mut template = claimed.name.as_str();
        let mut report = report;
        if claimed.name == "review" {
            match earlier_report(&artifact_dir, &events, &claimed.stage_id)? {
                Earlier::Repair(original) => {
                    template = "review-repair";
                    report = Some(original.quoted());
                }
                Earlier::Input(first) => report = Some(first.quoted()),
                Earlier::Nothing => {}
            }
        }
        Ok(pizza_delivery_core::prompt::render_template(
            &self.templates(),
            template,
            &Vars {
                job: claimed.job.id.as_str(),
                stage: &claimed.name,
                task: &claimed.job.prompt,
                handoff_path: &run.handoff_path.to_string_lossy(),
                artifact_dir: &artifact_dir.to_string_lossy(),
                spec_dir: &spec_dir(&claimed.job.id),
                previous_handoff: previous.as_deref(),
                review_report: report.as_deref(),
                inherited_assumptions: &inherited,
                auto_at: self.config.gate.auto_at,
            },
        ))
    }
}
